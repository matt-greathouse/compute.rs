use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use url::Url;

pub const BUILTIN_IDS: &[&str] = &[
    "desktop", "chrome", "edge", "brave", "chromium", "firefox", "zen", "discord", "steam",
    "amazon",
];
pub fn permit(condition: bool, reason: &str) -> Result<()> {
    ensure!(condition, ComputeError::PermissionDenied(reason.to_owned()));
    Ok(())
}
impl Settings {
    pub fn full(&self) -> bool {
        self.access == "full"
    }
    pub fn configured(&self) -> Result<()> {
        permit(
            self.full() || self.access == "limited",
            "Choose Full Access or Limited Access in the local compute.rs settings first.",
        )
    }
    pub fn require_full(&self) -> Result<()> {
        self.configured()?;
        permit(
            self.full(),
            "This action needs Full Access. compute.rs cannot isolate it to an allowed target.",
        )
    }
    pub fn enabled(&self, id: &str) -> bool {
        !self.disabled_apps.iter().any(|s| s == id)
    }
    pub fn allows_site(&self, url: &str) -> bool {
        let Ok(u) = Url::parse(url) else { return false };
        u.scheme() == "https"
            && u.password().is_none()
            && u.username().is_empty()
            && u.port().is_none()
            && u.domain().is_some_and(|host| {
                self.full()
                    || (self.access == "limited" && self.allowed_sites.iter().any(|v| v == host))
            })
    }
    pub fn allows_path(&self, path: &Path) -> bool {
        self.full()
            || (self.access == "limited" && self.allowed_apps.iter().any(|v| Path::new(v) == path))
    }
    // Bind queued work and operation history to the exact set of grants.
    pub fn policy_id(&self) -> String {
        let mut h = DefaultHasher::new();
        (
            &self.access,
            &self.allowed_apps,
            &self.allowed_sites,
            &self.disabled_apps,
            &self.executables,
            &self.apps,
            &self.browser,
            &self.browser_profile,
            &self.browser_epoch,
            &self.proxy,
        )
            .hash(&mut h);
        format!("{:016x}", h.finish())
    }
    pub fn check_policy(&self, policy: Option<&str>) -> Result<()> {
        self.configured()?;
        permit(
            policy.is_none_or(|id| id == self.policy_id()),
            "Access changed. Start a new request.",
        )
    }
    pub(super) fn validate_access(&self) -> Result<()> {
        ensure!(
            matches!(self.access.as_str(), "unconfigured" | "limited" | "full"),
            "Invalid access level"
        );
        for name in &self.allowed_sites {
            let u = Url::parse(&format!("https://{name}/"))?;
            ensure!(
                u.domain() == Some(name.as_str())
                    && !name.ends_with('.')
                    && !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'),
                "Use an exact lowercase hostname, e.g. example.com"
            );
        }
        for path in self.allowed_apps.iter().chain(self.executables.values()) {
            ensure!(
                Path::new(path).is_absolute(),
                "Choose an application executable with an absolute path"
            );
        }
        ensure!(
            self.disabled_apps
                .iter()
                .chain(self.executables.keys())
                .all(|k| valid_name(k)),
            "Invalid application identifier"
        );
        Ok(())
    }
}
#[test]
fn site_permissions_are_exact_and_independent() {
    let mut s = Settings::default();
    assert!(s.configured().is_err());
    s.access = "limited".into();
    s.allowed_sites.push("example.com".into());
    assert!(s.allows_site("https://EXAMPLE.com/a"));
    for url in [
        "https://sub.example.com",
        "https://example.com.other",
        "http://example.com",
        "https://example.com:8443",
        "https://example.com@other.org",
        "https://user@example.com",
        "file:///tmp",
    ] {
        assert!(!s.allows_site(url), "{url}");
    }
    let old = s.policy_id();
    s.allowed_sites.clear();
    assert!(s.check_policy(Some(&old)).is_err());
}
