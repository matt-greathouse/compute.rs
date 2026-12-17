pub mod inventory;
use anyhow::{Context, Result, ensure};
use compute_core::{Settings, valid_name};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

pub const BROWSERS: &[&str] = &["chrome", "edge", "brave", "chromium", "firefox", "zen"];
pub const NATIVE: &[&str] = &["discord", "steam"];
pub fn chromium(id: &str) -> bool {
    matches!(id, "chrome" | "edge" | "brave" | "chromium")
}
pub fn reserved(id: &str) -> bool {
    compute_core::BUILTIN_IDS.contains(&id)
}
#[derive(Debug, Serialize, Clone)]
pub struct App {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub installed: bool,
    pub enabled: bool,
    pub available: bool,
    pub executable: Option<PathBuf>,
    pub capabilities: Vec<String>,
    pub reason: String,
    pub hosts: Vec<String>,
    #[serde(skip)]
    pub script: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    title: String,
    kind: String,
    #[serde(default)]
    platforms: Vec<String>,
    #[serde(default)]
    hosts: Vec<String>,
    #[serde(default)]
    target: Option<String>,
}
pub type Catalog = BTreeMap<String, App>;
fn definition(id: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match id {
        "chrome" => (
            "Google Chrome",
            r"Google\Chrome\Application\chrome.exe",
            "Google Chrome",
            "/opt/google/chrome/chrome google-chrome google-chrome-stable",
        ),
        "edge" => (
            "Microsoft Edge",
            r"Microsoft\Edge\Application\msedge.exe",
            "Microsoft Edge",
            "/opt/microsoft/msedge/msedge microsoft-edge microsoft-edge-stable",
        ),
        "brave" => (
            "Brave",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            "Brave Browser",
            "brave-browser brave",
        ),
        "chromium" => (
            "Chromium",
            r"Chromium\Application\chrome.exe",
            "Chromium",
            "chromium chromium-browser",
        ),
        "firefox" => (
            "Firefox",
            r"Mozilla Firefox\firefox.exe",
            "Firefox",
            "firefox",
        ),
        "zen" => ("Zen", r"Zen Browser\zen.exe", "Zen", "zen zen-browser"),
        "discord" => (
            "Discord",
            r"Discord\Discord.exe",
            "Discord",
            "discord Discord",
        ),
        "steam" => (
            "Steam",
            r"Steam\steam.exe",
            "Steam",
            "steam /usr/games/steam",
        ),
        _ => ("Desktop", "", "", ""),
    }
}
pub fn canonical(path: &Path) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    #[cfg(windows)]
    if !path.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.metadata().ok()?.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    dunce::canonicalize(path).ok()
}
pub fn executable(s: &Settings, id: &str) -> Option<PathBuf> {
    if id == "amazon" {
        return None;
    }
    if let Some(path) = s.executables.get(id) {
        return canonical(Path::new(path));
    }
    if !reserved(id) || id == "desktop" {
        return None;
    }
    let (_, win, mac, linux) = definition(id);
    let mut paths = vec![];
    if cfg!(windows) {
        for k in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = env::var_os(k).map(PathBuf::from) {
                paths.push(base.join(win));
                if id == "zen" {
                    paths.push(base.join(r"Zen\zen.exe"));
                    paths.push(base.join(r"Programs\Zen Browser\zen.exe"));
                }
                if id == "discord"
                    && let Ok(entries) = fs::read_dir(base.join("Discord"))
                {
                    let mut versions: Vec<_> = entries
                        .flatten()
                        .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
                        .map(|e| e.path().join("Discord.exe"))
                        .collect();
                    versions.sort();
                    paths.extend(versions.into_iter().rev());
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        for dir in [
            PathBuf::from("/Applications"),
            PathBuf::from(env::var_os("HOME")?).join("Applications"),
        ] {
            let name = match id {
                "zen" => "zen",
                "firefox" => "firefox",
                "steam" => "steam_osx",
                _ => mac,
            };
            let bin = dir.join(format!("{mac}.app/Contents/MacOS"));
            paths.push(bin.join(name));
            paths.push(bin.join(mac));
        }
    } else {
        for bin in linux.split_whitespace() {
            for dir in ["/usr/bin", "/usr/local/bin", "/snap/bin", "/opt"] {
                paths.push(Path::new(dir).join(bin));
            }
        }
    }
    paths.iter().find_map(|p| canonical(p))
}
pub fn browser_for(s: &Settings) -> Option<String> {
    (s.enabled(&s.browser) && executable(s, &s.browser).is_some()).then(|| s.browser.clone())
}
pub fn built_in(s: &Settings, id: &str) -> App {
    if id == "amazon" {
        let enabled = s.enabled(id);
        let browser = browser_for(s);
        let reason = if !enabled {
            "Disabled"
        } else if browser.is_none() {
            "Choose an installed, enabled browser in Apps"
        } else if !s.allows_site("https://www.amazon.com/") {
            "Needs access"
        } else {
            ""
        };
        let mut commands = vec!["search", "get_product", "get_reviews", "view_cart"];
        if s.full()
            || browser
                .as_deref()
                .and_then(|b| executable(s, b))
                .is_some_and(|p| s.allows_path(&p))
        {
            commands.push("add_to_cart");
        }
        return App {
            id: id.into(),
            title: "Amazon.com".into(),
            kind: "website".into(),
            installed: true,
            enabled,
            available: reason.is_empty(),
            executable: None,
            capabilities: commands.into_iter().map(String::from).collect(),
            reason: reason.into(),
            hosts: vec!["www.amazon.com".into()],
            script: "builtin:amazon".into(),
        };
    }
    let browser = BROWSERS.contains(&id);
    let desktop = id == "desktop";
    let path = executable(s, id);
    let installed = desktop || path.is_some();
    let allowed = s.full()
        || (s.access == "limited" && (desktop || path.as_ref().is_some_and(|p| s.allows_path(p))));
    let enabled = s.enabled(id);
    let mut commands = if desktop {
        vec![
            "status",
            "observe",
            "open_application",
            "focus_application",
            "click",
            "type_text",
            "press_key",
            "scroll",
            "wait_stable",
        ]
    } else if browser {
        vec!["launch", "focus", "new_tab"]
    } else {
        vec![
            "launch",
            "focus",
            "observe",
            "search",
            if id == "steam" {
                "open_library_page"
            } else {
                "open_channel"
            },
        ]
    };
    if browser {
        if s.full() || !s.allowed_sites.is_empty() {
            commands.push("open_url");
        }
        if s.full() {
            commands.extend(["back", "forward", "reload"]);
        }
        if s.full() || !s.allowed_sites.is_empty() {
            commands.extend(["list_tabs", "activate_tab", "inspect"]);
        }
    }
    if !s.full() && desktop {
        commands.retain(|v| {
            matches!(
                *v,
                "status"
                    | "observe"
                    | "open_application"
                    | "focus_application"
                    | "type_text"
                    | "press_key"
            ) || ((cfg!(windows) || !s.allowed_sites.is_empty())
                && matches!(*v, "click" | "scroll"))
        });
    }
    if desktop && s.access == "limited" && !s.allowed_sites.is_empty() && browser_for(s).is_some() {
        commands.push("open_website");
    }
    let reason = if !installed {
        "Not installed"
    } else if !enabled {
        "Disabled"
    } else if !allowed {
        "Needs access"
    } else {
        ""
    };
    App {
        id: id.into(),
        title: definition(id).0.into(),
        kind: if browser {
            "browser"
        } else if desktop {
            "desktop"
        } else {
            "native"
        }
        .into(),
        installed,
        enabled,
        available: reason.is_empty(),
        executable: path,
        capabilities: commands.into_iter().map(String::from).collect(),
        reason: reason.into(),
        hosts: vec![],
        script: format!("builtin:{id}"),
    }
}
fn package(s: &Settings, id: &str, file: &str) -> Result<App> {
    let path = Path::new(file);
    let mut app = App {
        id: id.into(),
        title: id.into(),
        kind: "lua".into(),
        installed: path.is_file(),
        enabled: s.enabled(id),
        available: false,
        executable: None,
        capabilities: vec![],
        hosts: vec![],
        reason: String::new(),
        script: file.into(),
    };
    let mut compatible = true;
    let mut allowed = s.configured().is_ok();
    if path.file_name().is_some_and(|v| v == "app.toml") {
        let m: Manifest = toml::from_str(&fs::read_to_string(path)?)?;
        ensure!(
            (m.id == id || legacy_alias(id, &m.id)) && valid_name(id) && !m.title.is_empty(),
            "Invalid package identity"
        );
        compatible = m.platforms.is_empty() || m.platforms.iter().any(|v| v == env::consts::OS);
        app.title = m.title;
        app.kind = m.kind;
        let entry = path.with_file_name("main.lua");
        app.installed = entry.is_file();
        app.script = entry.to_string_lossy().into_owned();
        match app.kind.as_str() {
            "website" => {
                ensure!(!m.hosts.is_empty(), "Missing website hosts");
                app.hosts = m.hosts;
                for h in &app.hosts {
                    ensure!(
                        h.bytes()
                            .all(|v| v.is_ascii_alphanumeric() || v == b'.' || v == b'-')
                            && !h.is_empty(),
                        "Invalid website hostname"
                    );
                    allowed &= s.allows_site(&format!("https://{h}/"));
                }
                compatible &= browser_for(s).is_some();
            }
            "native" | "browser" => {
                let key = m.target.context("Missing target")?;
                app.executable = executable(s, &key);
                compatible &= app.executable.is_some();
                allowed &= app.executable.as_ref().is_some_and(|p| s.allows_path(p));
            }
            "lua" => {}
            _ => anyhow::bail!("Unknown package kind"),
        }
    }
    app.reason = if !app.installed {
        "Package missing"
    } else if !compatible {
        "Requires a compatible application or platform"
    } else if !app.enabled {
        "Disabled"
    } else if !allowed {
        "Needs access"
    } else {
        ""
    }
    .into();
    app.available = app.reason.is_empty();
    Ok(app)
}
// Settings::at assigns these aliases to packages whose name became reserved.
fn legacy_alias(id: &str, original: &str) -> bool {
    reserved(original)
        && id
            .strip_prefix(&format!("local_{original}"))
            .is_some_and(|suffix| {
                suffix.is_empty()
                    || suffix
                        .strip_prefix('_')
                        .and_then(|n| n.parse::<usize>().ok())
                        .is_some_and(|n| n >= 2)
            })
}
pub fn discover(s: &Settings) -> Catalog {
    let mut apps = Catalog::new();
    for &id in compute_core::BUILTIN_IDS {
        apps.insert(id.into(), built_in(s, id));
    }
    for (id, path) in &s.apps {
        if reserved(id) {
            continue;
        }
        let entry = package(s, id, path).unwrap_or_else(|e| App {
            id: id.clone(),
            title: id.clone(),
            kind: "lua".into(),
            installed: false,
            enabled: false,
            available: false,
            reason: e.to_string(),
            script: String::new(),
            executable: None,
            capabilities: vec![],
            hosts: vec![],
        });
        apps.insert(id.clone(), entry);
    }
    apps
}

pub fn process(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        };
        let mut buf = vec![0u16; 32768];
        let mut size = buf.len() as u32;
        // Only query the kernel's image name. Never use the window title as identity.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(h);
            if ok == 0 {
                return None;
            }
        }
        canonical(&PathBuf::from(std::ffi::OsString::from_wide(
            &buf[..size as usize],
        )))
    }
    #[cfg(target_os = "linux")]
    {
        canonical(&PathBuf::from(format!("/proc/{pid}/exe")))
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn proc_pidpath(pid: i32, buf: *mut std::ffi::c_void, size: u32) -> i32;
        }
        let mut buf = [0u8; 4096];
        let n = unsafe { proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
        if n <= 0 {
            return None;
        }
        canonical(Path::new(
            std::str::from_utf8(&buf[..n as usize])
                .ok()?
                .trim_end_matches('\0'),
        ))
    }
}
pub fn identify(s: &Settings, path: &Path) -> Option<String> {
    BROWSERS
        .iter()
        .chain(NATIVE)
        .find(|id| executable(s, id).as_deref() == Some(path))
        .map(|s| s.to_string())
}
#[test]
fn identities_are_paths_and_disabled_apps_are_unavailable() {
    let exe = std::env::current_exe().unwrap();
    let mut cfg = Settings {
        access: "limited".into(),
        ..Settings::default()
    };
    cfg.executables
        .insert("steam".into(), exe.to_string_lossy().to_string());
    assert!(!built_in(&cfg, "steam").available);
    cfg.allowed_apps.push(exe.to_string_lossy().to_string());
    assert!(built_in(&cfg, "steam").available);
    cfg.disabled_apps.push("steam".into());
    assert!(!built_in(&cfg, "steam").available);
    assert_eq!(process(std::process::id()).unwrap(), exe);
}

pub fn install(root: &Path, manifest: &Path, s: &Settings) -> Result<(String, String)> {
    ensure!(
        manifest.file_name().is_some_and(|v| v == "app.toml"),
        "Select an app.toml package manifest"
    );
    let m: Manifest = toml::from_str(&fs::read_to_string(manifest)?)?;
    ensure!(
        valid_name(&m.id) && !reserved(&m.id) && !s.apps.contains_key(&m.id),
        "App name already registered or reserved"
    );
    let app = package(
        s,
        &m.id,
        manifest.to_str().context("Invalid manifest path")?,
    )?;
    ensure!(app.installed, "Missing main.lua");
    let dir = root.join("apps").join(&m.id);
    let modules = manifest.with_file_name("modules");
    compute_core::private_dir(&root.join("apps"))?;
    fs::create_dir(&dir)
        .context("An app directory already exists. Choose a different package ID.")?;
    fs::copy(manifest, dir.join("app.toml"))?;
    fs::copy(app.script, dir.join("main.lua"))?;
    if modules.is_dir() && !modules.is_symlink() {
        fs::create_dir(dir.join("modules"))?;
        for file in fs::read_dir(modules)? {
            let f = file?;
            if f.file_type()?.is_file() && f.path().extension().is_some_and(|v| v == "lua") {
                fs::copy(f.path(), dir.join("modules").join(f.file_name()))?;
            }
        }
    }
    Ok((m.id, dir.join("app.toml").to_string_lossy().into_owned()))
}
