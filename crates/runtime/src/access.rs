use super::*;
use native::catalog::{self, BROWSERS};
use std::process::Command as Process;

fn denied(reason: &str) -> anyhow::Error {
    ComputeError::PermissionDenied(reason.to_string()).into()
}
fn identity(w: &Value) -> Result<PathBuf> {
    w["pid"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .and_then(catalog::process)
        .ok_or_else(|| denied("Cannot verify window owner"))
}
fn is_browser(path: &Path, cfg: &Settings) -> bool {
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    [
        "chrome", "chromium", "edge", "brave", "firefox", "zen", "opera", "safari", "vivaldi",
        "browser",
    ]
    .iter()
    .any(|b| stem.contains(b))
        || catalog::identify(cfg, path).is_some_and(|id| BROWSERS.contains(&id.as_str()))
}
fn verify(cfg: &Settings, w: &Value) -> Result<PathBuf> {
    let path = identity(w)?;
    permit(
        cfg.allows_path(&path),
        "This application's executable is not on the allowlist.",
    )?;
    permit(
        !is_browser(&path, cfg),
        "Use the browser tools and an allowed website.",
    )?;
    permit(
        !path
            .file_stem()
            .unwrap_or_default()
            .eq_ignore_ascii_case("compute-desktop"),
        "Settings is local only.",
    )?;
    Ok(path)
}
fn active() -> Result<Value> {
    native::active().map_err(|_| denied("Cannot verify the foreground window"))
}
fn focus(cfg: &Settings, path: &Path, launch: bool) -> Result<Value> {
    if let Some(w) = native::windows()?
        .into_iter()
        .find(|w| identity(w).as_deref().ok() == Some(path))
    {
        Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
        native::execute("window.activate", &json!({"id":w["id"]}))?;
    } else if launch {
        Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
        Process::new(path).spawn()?;
    } else {
        bail!("Application is not running")
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(6) {
        Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
        if let Ok(w) = active()
            && identity(&w).as_deref().ok() == Some(path)
        {
            return Ok(w);
        }
        sleep(Duration::from_millis(60));
    }
    bail!("Could not verify application focus")
}
fn target(cfg: &Settings, q: &str) -> Result<PathBuf> {
    let found: Vec<_> = cfg
        .allowed_apps
        .iter()
        .map(PathBuf::from)
        .filter(|p| {
            p.to_string_lossy() == q
                || p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(q))
                || catalog::identify(cfg, p).as_deref() == Some(q)
        })
        .collect();
    permit(
        found.len() == 1,
        "Choose one executable from the allowlist.",
    )?;
    let path = found.into_iter().next().unwrap();
    permit(
        catalog::canonical(&path).as_ref() == Some(&path)
            && !is_browser(&path, cfg)
            && !path
                .file_stem()
                .unwrap_or_default()
                .eq_ignore_ascii_case("compute-desktop"),
        "Use a verified native application.",
    )?;
    Ok(path)
}
fn current(cfg: &Settings, path: &Path) -> Result<Value> {
    Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
    let w = active()?;
    permit(identity(&w)?.as_path() == path, "Application lost focus.")?;
    Ok(w)
}
fn checked_text(cfg: &Settings, path: &Path, text: &str) -> Result<Value> {
    permit(
        text.len() <= 4096 && !text.chars().any(char::is_control),
        "Use plain text without control characters.",
    )?;
    for ch in text.chars() {
        current(cfg, path)?;
        native::execute("keyboard.type", &json!({"text":ch.to_string()}))?;
    }
    Ok(json!({"performed":"keyboard.type"}))
}
pub(super) fn limited(cfg: &Settings, m: &str, p: &Value, root: &Path) -> Result<Value> {
    permit(
        p["observe"] != true,
        "Automatic desktop captures are disabled in Limited Access.",
    )?;
    match m {
        "desktop.status" => native::session_state(),
        "desktop.state" | "window.active" | "app.active" => {
            let mut w = active()?;
            let path = identity(&w)?;
            if is_browser(&path, cfg) {
                let suggested = browser::suggestion(cfg, &path, root);
                permit(suggested.is_some(), "Browser or website access required.")?;
                w = json!({"suggested_app":suggested});
            } else {
                verify(cfg, &w)?;
                w["suggested_app"] =
                    json!(catalog::identify(cfg, &path).filter(|id| cfg.enabled(id)));
            }
            if m == "desktop.state" {
                Ok(json!({"frontmost_app":w,"active_window":w}))
            } else {
                Ok(w)
            }
        }
        "window.list" => Ok(
            json!({"windows":native::windows()?.into_iter().filter(|w|verify(cfg,w).is_ok()).collect::<Vec<_>>()}),
        ),
        "app.launch" => focus(cfg, &target(cfg, field(p, "name")?)?, true),
        "window.activate" | "app.activate" => {
            let w = native::windows()?
                .into_iter()
                .find(|v| {
                    p["id"].is_string() && p["id"] == v["id"]
                        || p["pid"].is_number() && p["pid"] == v["pid"]
                })
                .ok_or_else(|| denied("Unknown window"))?;
            verify(cfg, &w)?;
            native::execute("window.activate", &json!({"id":w["id"]}))
        }
        "browser.open" => browser::limited_open(cfg, p, root),
        "keyboard.type" | "keyboard.press" | "mouse.click" | "mouse.move" | "mouse.scroll" => {
            let w = active()?;
            let path = verify(cfg, &w)?;
            permit(
                p["focus_pid"].is_null() || p["focus_pid"] == w["pid"],
                "Application lost focus.",
            )?;
            if let Some(name) = p["focus"].as_str().or(p["focus_app"].as_str()) {
                permit(matches_app(&w, name), "Application lost focus.")?
            }
            permit(
                p["target"].is_null()
                    && p["at"].is_null()
                    && p["rect"].is_null()
                    && p["paste"] != true,
                "Use direct input on a verified target.",
            )?;
            if m == "keyboard.type" {
                return checked_text(cfg, &path, p["text"].as_str().context("missing text")?);
            }
            if m == "keyboard.press" {
                let key = field(p, "keys")?.to_ascii_lowercase();
                permit(
                    matches!(
                        key.as_str(),
                        "enter"
                            | "tab"
                            | "escape"
                            | "backspace"
                            | "delete"
                            | "up"
                            | "down"
                            | "left"
                            | "right"
                            | "home"
                            | "end"
                            | "space"
                    ),
                    "Only navigation and editing keys are available in Limited Access.",
                )?;
                current(cfg, &path)?;
                return native::execute(m, &json!({"keys":key}));
            }
            let (x, y) = (native::integer(p, "x")?, native::integer(p, "y")?);
            let w = current(cfg, &path)?;
            native::verify_point(&w, x, y)?;
            native::execute(
                m,
                &json!({"x":x,"y":y,"instant":true,"button":p["button"],"dy":p["dy"],"dx":p["dx"],"humanize":false,"duration_ms":0,"click_hold_ms":0}),
            )
        }
        _ => Err(denied(
            "This action cannot be isolated to an allowed app in Limited Access.",
        )),
    }
}
pub(super) fn integration(cfg: &Settings, p: &Value, root: &Path) -> Result<Value> {
    let id = field(p, "app")?;
    let action = field(p, "action")?;
    permit(
        catalog::reserved(id) && id != "desktop",
        "Unknown integration",
    )?;
    let app = catalog::built_in(cfg, id);
    permit(
        app.available && app.capabilities.iter().any(|c| c == action),
        "Integration unavailable or disabled.",
    )?;
    let path = app.executable.context("Application not installed")?;
    if !cfg.full() && app.kind == "native" {
        permit(
            !is_browser(&path, cfg)
                && !path
                    .file_stem()
                    .unwrap_or_default()
                    .eq_ignore_ascii_case("compute-desktop"),
            "Native integration requires a non-browser application.",
        )?;
    }
    if app.kind == "browser" {
        return browser::control(cfg, id, action, p, root, &path);
    }
    if action == "open_library_page" {
        let game = field(p, "query")?.parse::<u32>()?;
        Process::new(path)
            .arg(format!("steam://nav/games/details/{game}"))
            .spawn()?;
        return Ok(json!({"game_id":game,"requested":"library_page"}));
    }
    let w = focus(cfg, &path, action == "launch")?;
    if action == "launch" || action == "focus" {
        return Ok(w);
    }
    if action == "observe" {
        let mut result = json!({"window":w,"app":id});
        if cfg.full() {
            current(cfg, &path)?;
            result["image"] = native::execute("screen.capture", &json!({"frontmost_window":true}))?
                ["path"]
                .clone();
        }
        return Ok(result);
    }
    let query = field(p, "query")?.trim();
    ensure!(
        query.len() <= 160 && !query.chars().any(char::is_control),
        "Invalid search text"
    );
    if id == "steam" {
        Process::new(&path).arg("steam://open/games").spawn()?;
    }
    let key = if action == "open_channel" {
        "primary+k"
    } else {
        "primary+f"
    };
    current(cfg, &path)?;
    native::execute("keyboard.press", &json!({"keys":key}))?;
    let start = Instant::now();
    loop {
        current(cfg, &path)?;
        if native::search_focused() {
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(4),
            "Search box could not be verified"
        );
        sleep(Duration::from_millis(70));
    }
    let term = if action == "open_channel" {
        ensure!(
            !query.trim_start_matches('#').is_empty(),
            "Enter a channel name"
        );
        format!("#{}", query.trim_start_matches('#'))
    } else {
        query.to_string()
    };
    for ch in term.chars() {
        permit(native::search_focused(), "Search box lost focus.")?;
        checked_text(cfg, &path, &ch.to_string())?;
    }
    if action == "open_channel" {
        current(cfg, &path)?;
        permit(native::search_focused(), "Quick switcher lost focus.")?;
        native::execute("keyboard.press", &json!({"keys":"Enter"}))?;
    }
    Ok(json!({"app":id,"requested":action,"query":term}))
}
