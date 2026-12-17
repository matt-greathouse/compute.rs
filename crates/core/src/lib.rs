mod access;
pub mod browser;
mod errors;
pub mod service;
pub use access::*;
pub mod protocol;
use anyhow::{Context, Result, ensure};
use directories::ProjectDirs;
pub use errors::ComputeError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub mod store;
pub use store::Store;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 70
        && !matches!(s, "__proto__" | "constructor" | "prototype" | "operation")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
pub fn private_dir(p: &Path) -> Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(p)?;
    Ok(())
}
pub fn home() -> Result<PathBuf> {
    let p = if let Some(p) = std::env::var_os("COMPUTE_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(p)
    } else {
        ProjectDirs::from("", "", "compute")
            .context("cannot resolve configuration directory")?
            .config_dir()
            .join("v2")
    };
    private_dir(&p)?;
    Ok(dunce::canonicalize(p)?)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().context("missing parent")?)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
pub fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub fn write_json(path: &Path, data: &Value) -> Result<()> {
    atomic(path, &serde_json::to_vec(data)?)
}
pub fn secret(name: &str) -> Result<keyring::Entry> {
    ensure!(
        name == "server-token" || name.strip_prefix("key-").is_some_and(valid_name),
        "invalid secret name"
    );
    Ok(keyring::Entry::new("compute.rs.v2", name)?)
}
pub fn credential(name: &str) -> Result<Option<String>> {
    let var = format!("COMPUTE_{}", name.to_uppercase().replace('-', "_"));
    if let Ok(v) = std::env::var(var) {
        return Ok(Some(v));
    }
    match secret(name)?.get_password() {
        Ok(s) => Ok(Some(s)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, ts_rs::TS)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[ts(type = "\"system\" | \"light\" | \"dark\"")]
    pub theme: String,
    #[ts(type = "\"unconfigured\" | \"limited\" | \"full\"")]
    pub access: String,
    pub allowed_apps: Vec<String>,
    pub allowed_sites: Vec<String>,
    pub disabled_apps: Vec<String>,
    pub executables: BTreeMap<String, String>,
    pub start_at_login: bool,
    pub active: String,
    pub profiles: BTreeMap<String, Profile>,
    pub providers: BTreeMap<String, Provider>,
    pub browser: String,
    pub browser_profile: String,
    #[serde(skip)]
    #[ts(skip)]
    pub browser_epoch: String,
    pub proxy: String,
    pub listen: String,
    pub origins: Vec<String>,
    pub apps: BTreeMap<String, String>,
    pub recording: bool,
    pub retention_days: u32,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, ts_rs::TS)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub provider: String,
    pub model: String,
    pub temperature: f64,
    #[ts(type = "number")]
    pub timeout: u64,
    #[serde(default)]
    #[ts(type = "Record<string, unknown>")]
    pub parameters: BTreeMap<String, Value>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, ts_rs::TS)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub endpoint: String,
    pub authenticated: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            start_at_login: false,
            active: "main".into(),
            profiles: BTreeMap::from([(
                "main".into(),
                Profile {
                    provider: "local".into(),
                    model: "local-model".into(),
                    temperature: 0.7,
                    timeout: 120,
                    parameters: BTreeMap::new(),
                },
            )]),
            providers: BTreeMap::from([(
                "local".into(),
                Provider {
                    endpoint: "http://127.0.0.1:8000/v1".into(),
                    authenticated: false,
                },
            )]),
            browser: "chrome".into(),
            browser_profile: "default".into(),
            browser_epoch: String::new(),
            proxy: String::new(),
            listen: "127.0.0.1:8787".into(),
            origins: vec![],
            apps: BTreeMap::new(),
            access: "unconfigured".into(),
            allowed_apps: vec![],
            allowed_sites: vec![],
            disabled_apps: vec![],
            executables: BTreeMap::new(),
            recording: false,
            retention_days: 14,
        }
    }
}
impl Settings {
    pub fn load() -> Result<Self> {
        Self::at(&home()?)
    }
    pub fn at(root: &Path) -> Result<Self> {
        let p = root.join("config.toml");
        let mut s: Self = if p.try_exists()? {
            toml::from_str(&fs::read_to_string(p)?)?
        } else {
            Self::default()
        };
        let links = root.join("browser-links.json");
        if links.try_exists()? {
            s.browser_epoch = field(&read_json(&links)?, "epoch")?.to_string();
        }
        if s.apps
            .get("desktop")
            .is_some_and(|v| v == "builtin:desktop")
        {
            s.apps.remove("desktop");
        }
        // Preserve legacy aliases when a bundled integration claims the same name.
        for id in BUILTIN_IDS {
            if let Some(script) = s.apps.remove(*id) {
                let mut name = format!("local_{id}");
                let mut suffix = 2;
                while s.apps.contains_key(&name) {
                    name = format!("local_{id}_{suffix}");
                    suffix += 1;
                }
                if !s.enabled(id) && s.enabled(&name) {
                    s.disabled_apps.push(name.clone());
                }
                s.apps.insert(name, script);
            }
        }
        s.validate()?;
        Ok(s)
    }
    pub fn validate(&self) -> Result<()> {
        self.validate_access()?;
        ensure!(
            matches!(self.theme.as_str(), "system" | "light" | "dark"),
            "invalid appearance"
        );
        ensure!(
            self.profiles.contains_key(&self.active),
            "choose an existing active profile"
        );
        for (n, p) in &self.profiles {
            ensure!(
                valid_name(n) && self.providers.contains_key(&p.provider),
                "invalid profile or missing provider for {n}"
            );
            ensure!(
                !p.model.trim().is_empty()
                    && (0.0..=2.).contains(&p.temperature)
                    && (1..=3600).contains(&p.timeout),
                "invalid model, temperature or timeout for {n}"
            );
        }
        for (n, p) in &self.providers {
            let url = url::Url::parse(&p.endpoint)?;
            ensure!(
                valid_name(n)
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
                    && (url.scheme() == "https"
                        || (url.scheme() == "http"
                            && matches!(
                                url.host_str(),
                                Some("localhost" | "127.0.0.1" | "[::1]")
                            ))),
                "{n} requires HTTPS or a local endpoint without credentials"
            );
        }
        ensure!(
            valid_name(&self.browser_profile)
                && matches!(
                    self.browser.as_str(),
                    "chrome" | "edge" | "chromium" | "brave" | "firefox" | "zen"
                ),
            "invalid browser or profile"
        );
        if !self.proxy.is_empty() {
            let u = url::Url::parse(&self.proxy)?;
            ensure!(
                matches!(u.scheme(), "http" | "https" | "socks5")
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.host().is_some(),
                "invalid proxy"
            );
        }
        ensure!(
            self.listen.parse::<std::net::SocketAddr>()?.port() != 0,
            "invalid port"
        );
        for o in &self.origins {
            let u = url::Url::parse(o)?;
            ensure!(
                matches!(u.scheme(), "http" | "https") && u.origin().ascii_serialization() == *o,
                "invalid origin {o}"
            );
        }
        ensure!(
            self.apps.iter().all(|(k, v)| valid_name(k)
                && !BUILTIN_IDS.contains(&k.as_str())
                && !v.trim().is_empty()
                && !v.starts_with("builtin:")),
            "invalid app name or path"
        );
        ensure!(
            (1..=3650).contains(&self.retention_days),
            "retention must be 1–3650 days"
        );
        Ok(())
    }
    pub fn save(&self) -> Result<()> {
        self.validate()?;
        atomic(
            &home()?.join("config.toml"),
            toml::to_string_pretty(self)?.as_bytes(),
        )
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u8,
    pub session: String,
    pub method: String,
    pub params: Value,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub deadline_ms: Option<i64>,
    #[serde(default)]
    pub operation_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub policy: Option<String>,
}
impl Request {
    pub fn new(session: &str, method: &str, params: Value, token: Option<String>) -> Self {
        Self {
            version: protocol::VERSION,
            session: session.into(),
            method: method.into(),
            params,
            token,
            deadline_ms: None,
            operation_id: None,
            policy: None,
        }
    }
}
pub fn ok(data: Value) -> Value {
    json!({"ok":true,"data":data})
}
pub fn error(code: &str, msg: impl ToString) -> Value {
    json!({"ok":false,"error":{"code":code,"message":msg.to_string(),"details":{}}})
}
pub fn data(r: Value) -> Result<Value> {
    ensure!(
        r["ok"] == true,
        "{}",
        r["error"]["message"].as_str().unwrap_or("command failed")
    );
    Ok(r["data"].clone())
}
pub fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("{k} must be a nonempty string"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip() -> Result<()> {
        let d = tempfile::tempdir()?;
        let s = Settings::default();
        atomic(
            &d.path().join("config.toml"),
            toml::to_string(&s)?.as_bytes(),
        )?;
        assert_eq!(Settings::at(d.path())?, s);
        Ok(())
    }
    #[test]
    fn invalid_names() {
        for s in ["", "..", "a/b", "a b", "a\\b"] {
            assert!(!valid_name(s))
        }
    }
    #[test]
    fn bad_provider() {
        for ep in [
            "http://example.org",
            "https://a:b@example.org",
            "http://localhost.evil.example",
        ] {
            let mut s = Settings::default();
            s.providers.get_mut("local").unwrap().endpoint = ep.into();
            assert!(s.validate().is_err())
        }
    }
}
