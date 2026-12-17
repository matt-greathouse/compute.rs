//! Browser information comes from a paired extension. All actions use native input.
use super::*;
use crate::bridge::{Connection, connect};
use compute_core::browser::{Query, Tab};
use native::catalog;
use std::process::Command as Process;
use url::Url;

fn website(cfg: &Settings, url: &str) -> bool {
    if cfg.full() {
        Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "https" | "http"))
    } else {
        cfg.allows_site(url)
    }
}
fn operation(p: &Value) -> Result<Query> {
    ensure!(
        p["read_only"] != false && p["port"].is_null() && p["browser_context_id"].is_null(),
        "CDP options removed. Select a paired profile."
    );
    if let Some(script) = p["script"].as_str() {
        ensure!(p["op"].is_null(), "Choose op or a legacy expression");
        return Ok(match script.trim() {
            "location.href" | "window.location.href" => Query::Url,
            "document.title" => Query::Title,
            "document.hasFocus()" => Query::Focus,
            _ => {
                bail!("Arbitrary JavaScript is unavailable. Use --op page, text, elements or rect.")
            }
        });
    }
    let op: Query = serde_json::from_value(p.get("op").cloned().unwrap_or(json!("page")))?;
    ensure!(
        !matches!(op, Query::Guard | Query::Tabs),
        "Internal operation"
    );
    Ok(op)
}
pub fn isolated(root: &Path, cfg: &Settings, b: &str) -> PathBuf {
    let mut dir = root.join("browsers").join(b).join(&cfg.browser_profile);
    if !cfg.full() {
        dir.push("limited")
    }
    dir
}
pub fn launch(
    root: &Path,
    cfg: &Settings,
    b: &str,
    separate: bool,
    install: bool,
) -> Result<Value> {
    permit(
        catalog::BROWSERS.contains(&b) && cfg.enabled(b),
        "Browser disabled or unsupported.",
    )?;
    let path = catalog::executable(cfg, b).context("Browser not installed")?;
    let mut cmd = Process::new(path);
    if separate {
        let dir = isolated(root, cfg, b);
        private_dir(&dir)?;
        if catalog::chromium(b) {
            cmd.arg(format!("--user-data-dir={}", dir.display()))
                .arg("--no-first-run");
            if !cfg.proxy.is_empty() {
                cmd.arg(format!("--proxy-server={}", cfg.proxy));
            }
        } else {
            cmd.args(["-no-remote", "-profile"]).arg(&dir);
        }
    }
    let page = if install {
        match b {
            "zen" | "firefox" => "about:debugging#/runtime/this-firefox",
            "edge" => "edge://extensions/",
            "brave" => "brave://extensions/",
            _ => "chrome://extensions/",
        }
    } else {
        "about:blank"
    };
    let child = cmd
        .arg(page)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(json!({"browser":b,"profile":if separate{"isolated"}else{"personal"},"pid":child.id()}))
}
fn focused(tabs: &[Tab]) -> Result<&Tab> {
    let mut iter = tabs.iter().filter(|t| t.active && t.focused);
    let t = iter.next().context("Focus the paired browser window")?;
    permit(iter.next().is_none(), "Ambiguous browser focus.")?;
    Ok(t)
}
fn same_window(w: &Value, path: &Path) -> bool {
    w["pid"]
        .as_u64()
        .and_then(|pid| catalog::process(pid as u32))
        .as_deref()
        == Some(path)
}
fn matches_bounds(w: &Value, t: &Tab) -> bool {
    let b = &w["bounds"];
    let [x, y, width, height] = t.bounds;
    if width <= 0.0 || height <= 0.0 {
        return false;
    }
    let scale = b["width"].as_f64().unwrap_or(0.0) / width;
    (0.4..=5.0).contains(&scale)
        && [("x", x), ("y", y), ("height", height)]
            .iter()
            .all(|(k, n)| {
                b[*k]
                    .as_f64()
                    .is_some_and(|v| (v - n * scale).abs() <= 32.0 * scale)
            })
}
fn verify(cfg: &Settings, conn: &Connection, w: &Value, t: &Tab) -> Result<()> {
    let path = catalog::executable(cfg, &conn.browser).context("Browser unavailable")?;
    permit(
        t.focused && same_window(w, &path) && matches_bounds(w, t) && conn.current(cfg),
        "Cannot verify active browser profile or window.",
    )
}
fn wait<T>(duration: Duration, mut poll: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let start = Instant::now();
    loop {
        if let Some(v) = poll()? {
            return Ok(v);
        }
        ensure!(
            start.elapsed() < duration,
            "Timed out verifying the paired browser"
        );
        sleep(Duration::from_millis(50));
    }
}
fn activate(cfg: &Settings, c: &Connection, path: &Path) -> Result<Value> {
    let tabs = c.tabs()?;
    if let Ok(t) = focused(&tabs) {
        let w = native::active()?;
        verify(cfg, c, &w, t)?;
        return Ok(w);
    }
    let candidates: Vec<_> = native::windows()?
        .into_iter()
        .filter(|w| same_window(w, path) && tabs.iter().any(|t| t.active && matches_bounds(w, t)))
        .collect();
    permit(
        candidates.len() == 1,
        "Focus the intended browser profile manually.",
    )?;
    Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
    native::execute("window.activate", &json!({"id":candidates[0]["id"]}))?;
    wait(Duration::from_secs(3), || {
        let w = native::active()?;
        let tabs = c.tabs()?;
        Ok(focused(&tabs)
            .ok()
            .filter(|t| verify(cfg, c, &w, t).is_ok() && w["id"] == candidates[0]["id"])
            .map(|_| w))
    })
}
fn inspect(cfg: &Settings, c: &Connection, p: &Value) -> Result<Value> {
    let op = operation(p)?;
    let tabs = c.tabs()?;
    let target = p["target_id"].as_str().unwrap_or("");
    let t = tabs
        .iter()
        .find(|t| {
            (if target.is_empty() {
                t.focused
            } else {
                c.target(t) == target
            }) && (p["target_focused"] != true || t.focused)
                && t.url
                    .starts_with(p["target_url_prefix"].as_str().unwrap_or(""))
                && t.title.contains(p["target_title"].as_str().unwrap_or(""))
        })
        .context("No matching tab in this connection")?;
    permit(website(cfg, &t.url), "Website unavailable or not allowed.")?;
    let fields = if matches!(op, Query::Records) {
        let fields: std::collections::BTreeMap<String, String> =
            serde_json::from_value(p["fields"].clone())?;
        ensure!(
            (1..=24).contains(&fields.len())
                && fields
                    .iter()
                    .all(|(k, v)| valid_name(k) && !v.is_empty() && v.len() <= 1024)
                && (1..=1024).contains(&field(p, "selector")?.len()),
            "Invalid records selector or fields"
        );
        Some(fields)
    } else {
        None
    };
    let mut result = c.query_fields(
        op.clone(),
        Some(t),
        p["selector"].as_str().map(String::from),
        None,
        fields,
    )?;
    if matches!(op, Query::Rect | Query::Elements | Query::Records)
        && t.focused
        && let Ok(w) = native::active()
        && verify(cfg, c, &w, t).is_ok()
        && let Ok(doc) = c.query(Query::Guard, Some(t), None, None)
        && doc["url"] == t.url
        && doc["frame"] == false
        && doc["focused"] == true
        && doc["ready"] == true
        && let Ok(view) = viewport(&w, &doc)
    {
        match op {
            Query::Records if doc["document"] == result["document"] => {
                if let Some(rows) = result["rows"].as_array_mut() {
                    for node in rows
                        .iter_mut()
                        .filter_map(Value::as_object_mut)
                        .flat_map(|r| r.values_mut())
                        .filter(|node| node.is_object())
                    {
                        node["screen_rect"] = view.screen_rect(&node["rect"]);
                    }
                }
            }
            Query::Rect if result.is_object() => result["screen_rect"] = view.screen_rect(&result),
            Query::Elements => {
                if let Some(rows) = result.as_array_mut() {
                    for row in rows {
                        row["screen_rect"] = view.screen_rect(&row["rect"]);
                    }
                }
            }
            _ => {}
        }
    }
    let after = c.tabs()?;
    permit(
        after.iter().any(|a| {
            a.id == t.id && a.url == t.url && a.window == t.window && (!t.focused || a.focused)
        }),
        "Tab changed during inspection.",
    )?;
    Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
    let w = if cfg.full() && p["target_focused"] == true {
        native::active()
            .ok()
            .filter(|w| verify(cfg, c, w, t).is_ok())
    } else {
        None
    };
    Ok(
        json!({"value":result,"browser":c.browser,"profile":c.profile,"managed":c.isolated,"launched":false,
 "target_id":c.target(t),"target_url":t.url,"target_title":t.title,"browser_pid":w.as_ref().map(|v|&v["pid"]),"window_id":w.as_ref().map(|v|&v["id"]),"zoom":t.zoom,"proxy_configured":c.isolated&&catalog::chromium(&c.browser)&&!cfg.proxy.is_empty()}),
    )
}
pub fn run(method: &str, p: &Value, root: &Path) -> Result<Value> {
    let cfg = Settings::at(root)?;
    let id = p["browser"].as_str().unwrap_or(&cfg.browser);
    ensure!(
        p["port"].is_null() && p["browser_context_id"].is_null(),
        "CDP options removed. Select a paired profile."
    );
    if method == "browser.inspect" {
        if !cfg.full() {
            permit(
                p["script"].is_null() && !cfg.allowed_sites.is_empty(),
                "Only structured queries on approved websites are available.",
            )?;
        }
        operation(p)?;
        let c = connect(root, &cfg, id, p["profile"].as_str())?;
        if p["native_window"] == true {
            cfg.require_full()?;
            let path = catalog::executable(&cfg, id).context("Browser unavailable")?;
            let w = activate(&cfg, &c, &path)?;
            let tabs = c.tabs()?;
            let t = focused(&tabs)?;
            return Ok(
                json!({"browser":id,"profile":c.profile,"browser_pid":w["pid"],"window_id":w["id"],"target_id":c.target(t),"value":t.url,"target_url":t.url,"proxy_configured":c.isolated&&catalog::chromium(id)&&!cfg.proxy.is_empty(),"launched":false}),
            );
        }
        return inspect(&cfg, &c, p);
    }
    let path = catalog::executable(&cfg, id).context("Browser unavailable")?;
    control(&cfg, id, "open_url", p, root, &path)
}
fn fresh(cfg: &Settings, c: &Connection, window: &Value, tab: i32) -> Result<()> {
    let current = Settings::load()?;
    current.check_policy(Some(&cfg.policy_id()))?;
    let tabs = c.tabs()?;
    let t = focused(&tabs)?;
    let w = native::active()?;
    permit(
        w["id"] == window["id"] && t.id == tab,
        "Browser target changed.",
    )?;
    verify(&current, c, &w, t)
}
fn key(cfg: &Settings, c: &Connection, w: &Value, tab: i32, keys: &str) -> Result<Value> {
    native::checked_input("keyboard.press", &json!({"keys":keys}), |_| {
        fresh(cfg, c, w, tab)
    })
}
// Zen's default new-tab shortcut opens a floating field above the old tab.
// The new tab ID only exists after the address is submitted.
#[derive(Debug, PartialEq)]
enum NewTab {
    Created,
    Floating,
    Waiting,
}

fn transition(
    browser: &str,
    before: &[Tab],
    current: &Tab,
    new_window: bool,
    address: bool,
) -> NewTab {
    if !before.iter().any(|a| a.id == current.id) {
        return NewTab::Created;
    }
    if browser == "zen"
        && !new_window
        && address
        && before.iter().any(|a| {
            a.focused && a.id == current.id && a.window == current.window && a.url == current.url
        })
    {
        return NewTab::Floating;
    }
    NewTab::Waiting
}
fn address_focused(_browser: &str) -> Result<bool> {
    #[cfg(windows)]
    if _browser == "zen" {
        return native::zen_address_focused();
    }
    native::search_focused_address()
}
fn open(cfg: &Settings, c: &Connection, w: &Value, p: &Value, url: Option<&str>) -> Result<Value> {
    let before = c.tabs()?;
    let previous = focused(&before)?;
    let new_window = p["new_window"] == true
        || (c.browser == "zen"
            && !cfg.full()
            && !blank(&previous.url)
            && !website(cfg, &previous.url));
    key(
        cfg,
        c,
        w,
        previous.id,
        if new_window { "primary+n" } else { "primary+t" },
    )?;
    let next = |allow_floating: bool| -> Result<Option<(i32, Value, NewTab)>> {
        let tabs = c.tabs()?;
        let Ok(t) = focused(&tabs) else {
            return Ok(None);
        };
        let window = native::active()?;
        if verify(cfg, c, &window, t).is_err() {
            return Ok(None);
        }
        let address = allow_floating
            && c.browser == "zen"
            && t.id == previous.id
            && address_focused(&c.browser)?;
        let state = transition(&c.browser, &before, t, new_window, address);
        if state == NewTab::Waiting || (!new_window && t.window != previous.window) {
            return Ok(None);
        }
        Ok(Some((t.id, window, state)))
    };
    let (mut tab, window, state) = wait(Duration::from_secs(5), || next(true))?;
    let floating = state == NewTab::Floating;
    if url.is_some() || floating {
        if !floating {
            key(cfg, c, &window, tab, "primary+l")?;
        }
        let check = |_: Option<(i32, i32)>| -> Result<()> {
            fresh(cfg, c, &window, tab)?;
            if floating || !cfg.full() {
                let tabs = c.tabs()?;
                let current = focused(&tabs)?;
                let outside_page = if floating && website(cfg, &current.url) {
                    let guard = c.query(Query::Guard, Some(current), None, None)?;
                    current.url == previous.url
                        && guard["focused"] == false
                        && guard["frame"] == false
                } else if floating
                    && cfg!(windows)
                    && cfg.full()
                    && current.url.starts_with("about:")
                {
                    // Privileged Zen pages cannot be inspected by the extension.
                    // address_focused verifies the toolbar outside the document.
                    current.url == previous.url
                } else {
                    blank(&current.url) && !current.url.is_empty()
                };
                permit(
                    outside_page && address_focused(&c.browser)?,
                    "Cannot verify the browser address field.",
                )?;
            }
            Ok(())
        };
        if floating {
            native::checked_input("keyboard.press", &json!({"keys":"primary+a"}), check)?;
        }
        native::checked_input(
            "keyboard.type",
            &json!({"text":url.unwrap_or("about:blank"),"paste":false}),
            check,
        )?;
        native::checked_input("keyboard.press", &json!({"keys":"enter"}), check)?;
        if floating {
            let (created, actual, _) = wait(Duration::from_secs(5), || next(false))?;
            permit(actual["id"] == window["id"], "Zen window changed.")?;
            tab = created;
        }
    }
    if url.is_some() {
        return wait(Duration::from_secs(12), || {
            Settings::load()?.check_policy(Some(&cfg.policy_id()))?;
            let tabs = c.tabs()?;
            let Ok(t) = focused(&tabs) else {
                return Ok(None);
            };
            permit(t.id == tab, "Focus changed during navigation.")?;
            if blank(&t.url) {
                return Ok(None);
            }
            permit(website(cfg, &t.url), "Destination is not approved.")?;
            verify(cfg, c, &native::active()?, t)?;
            let Ok(doc) = c.query(Query::Guard, Some(t), None, None) else {
                return Ok(None);
            };
            if doc["ready"] != true || doc["focused"] != true || doc["url"] != t.url {
                return Ok(None);
            }
            fresh(cfg, c, &window, tab)?;
            Ok(Some(
                json!({"pid":window["pid"],"url":t.url,"browser":c.browser,"profile":c.profile,"target_id":c.target(t),"host":Url::parse(&t.url)?.domain()}),
            ))
        });
    }
    Ok(
        json!({"browser":c.browser,"profile":c.profile,"target_id":format!("{}-{tab}",c.generation)}),
    )
}
fn blank(url: &str) -> bool {
    matches!(
        url,
        "" | "about:blank"
            | "about:newtab"
            | "about:home"
            | "chrome://newtab/"
            | "chrome://new-tab-page/"
            | "edge://newtab/"
            | "brave://newtab/"
    )
}
pub fn control(
    cfg: &Settings,
    id: &str,
    action: &str,
    p: &Value,
    root: &Path,
    path: &Path,
) -> Result<Value> {
    if action == "open_url" {
        let url = field(p, "url")?;
        permit(
            !url.chars().any(char::is_control) && website(cfg, url),
            "Choose an allowed web URL.",
        )?;
    }
    let c = connect(root, cfg, id, p["profile"].as_str())?;
    match action {
        "inspect" => return inspect(cfg, &c, p),
        "list_tabs" => {
            let rows: Vec<_> = c
                .tabs()?
                .iter()
                .filter(|t| website(cfg, &t.url))
                .map(|t| {
                    let target_id = c.target(t);
                    json!({"target_id":target_id,"url":t.url,"title":t.title,"focused":t.focused})
                })
                .collect();
            return Ok(json!({"tabs":rows}));
        }
        _ => {}
    }
    let w = activate(cfg, &c, path)?;
    let tabs = c.tabs()?;
    let t = focused(&tabs)?;
    match action {
        "launch" | "focus" => Ok(json!({"focused":id,"profile":c.profile})),
        "new_tab" => open(cfg, &c, &w, p, None),
        "open_url" => open(cfg, &c, &w, p, Some(field(p, "url")?)),
        "activate_tab" => {
            let target = field(p, "target_id")?;
            let dest = tabs
                .iter()
                .find(|a| c.target(a) == target && a.window == t.window && website(cfg, &a.url))
                .context("Tab unavailable in this window")?;
            let mut current = t.id;
            for _ in 0..=tabs.len() {
                let now = c.tabs()?;
                let active = focused(&now)?;
                permit(
                    active.id == current && active.window == dest.window,
                    "Tab changed.",
                )?;
                if current == dest.id {
                    permit(website(cfg, &active.url), "Website access denied.")?;
                    return Ok(json!({"target_id":target}));
                }
                permit(
                    cfg.full()
                        || now
                            .iter()
                            .filter(|a| a.window == dest.window)
                            .all(|a| website(cfg, &a.url)),
                    "Close unapproved sites before cycling tabs.",
                )?;
                key(cfg, &c, &w, current, "ctrl+tab")?;
                current = wait(Duration::from_secs(2), || {
                    Ok(focused(&c.tabs()?)
                        .ok()
                        .filter(|a| a.id != current)
                        .map(|a| a.id))
                })?;
            }
            bail!("Unable to select tab")
        }
        _ => {
            cfg.require_full()?;
            let keys = match action {
                "back" => native::BROWSER_BACK,
                "forward" => {
                    if cfg!(target_os = "macos") {
                        "cmd+]"
                    } else {
                        "alt+right"
                    }
                }
                "reload" => "primary+r",
                _ => bail!("Unsupported browser action"),
            };
            key(cfg, &c, &w, t.id, keys)
        }
    }
}
pub(super) fn suggestion(cfg: &Settings, path: &Path, root: &Path) -> Option<String> {
    let b = catalog::identify(cfg, path)?;
    let c = connect(root, cfg, &b, None).ok()?;
    let tabs = c.tabs().ok()?;
    let t = focused(&tabs).ok()?;
    verify(cfg, &c, &native::active().ok()?, t).ok()?;
    if website(cfg, &t.url)
        && let Some(host) = Url::parse(&t.url).ok()?.domain()
        && let Some(a) = catalog::discover(cfg)
            .into_values()
            .find(|a| a.available && a.hosts.contains(&host.to_owned()))
    {
        return Some(a.id);
    }
    cfg.allows_path(path).then_some(b)
}
struct Viewport {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    sx: f64,
    sy: f64,
}
impl Viewport {
    fn screen_rect(&self, rect: &Value) -> Value {
        let (Some(x), Some(y), Some(width), Some(height)) = (
            rect["x"].as_f64(),
            rect["y"].as_f64(),
            rect["width"].as_f64(),
            rect["height"].as_f64(),
        ) else {
            return Value::Null;
        };
        json!({"x":self.x+x*self.sx,"y":self.y+y*self.sy,"width":width*self.sx,"height":height*self.sy})
    }
    fn page_point(&self, point: (i32, i32)) -> Result<[f64; 2]> {
        let dx = f64::from(point.0) - self.x;
        let dy = f64::from(point.1) - self.y;
        permit(
            (0.0..self.width).contains(&dx) && (0.0..self.height).contains(&dy),
            "Point outside the web document.",
        )?;
        Ok([dx / self.sx, dy / self.sy])
    }
}
fn viewport(w: &Value, doc: &Value) -> Result<Viewport> {
    let mut candidates = vec![];
    for b in native::document_bounds()? {
        let (Some(x), Some(y), Some(width), Some(height)) = (
            b["x"].as_f64(),
            b["y"].as_f64(),
            b["width"].as_f64(),
            b["height"].as_f64(),
        ) else {
            continue;
        };
        let sx = width / doc["width"].as_f64().context("Missing viewport width")?;
        let sy = height / doc["height"].as_f64().context("Missing viewport height")?;
        if (0.15..=10.).contains(&sx) && (sx - sy).abs() < 0.025 * sx {
            candidates.push(Viewport {
                x,
                y,
                width,
                height,
                sx,
                sy,
            });
        }
    }
    permit(
        candidates.len() == 1 && native::active()?["id"] == w["id"],
        "Point outside the verified web document.",
    )?;
    Ok(candidates.remove(0))
}
fn validate_doc(cfg: &Settings, t: &Tab, d: &Value, m: &str) -> Result<()> {
    permit(
        website(cfg, &t.url)
            && d["url"] == t.url
            && d["ready"] == true
            && d["focused"] == true
            && d["frame"] == false
            && d["hit"] == true,
        "Focus an approved top-level page.",
    )?;
    if m == "keyboard.type" {
        permit(d["editable"] == true, "Focus an editable page field.")?
    }
    Ok(())
}
fn browser_input(
    cfg: &Settings,
    root: &Path,
    w: &Value,
    m: &str,
    point: Option<(i32, i32)>,
    expected: &Value,
) -> Result<(String, i32, String)> {
    let path = access::identity(w)?;
    let id = catalog::identify(cfg, &path)
        .context("Unsupported browser. Pair a supported browser in Apps.")?;
    let c = connect(root, cfg, &id, None)?;
    let tabs = c.tabs()?;
    let t = focused(&tabs)?;
    verify(cfg, &c, w, t)?;
    permit(!t.url.is_empty(), "Browser navigation is in progress.")?;
    if let Some((x, y)) = point {
        native::verify_browser_point(w, x, y)?;
    }
    let mut document = t.url.clone();
    if !cfg.full() || !expected.is_null() {
        permit(
            cfg.allows_path(&path) && website(cfg, &t.url),
            "Grant access to this browser and website.",
        )?;
        let selector = expected.get("selector").and_then(Value::as_str);
        let doc = c.query(Query::Guard, Some(t), None, None)?;
        validate_doc(cfg, t, &doc, m)?;
        if let Some(selector) = selector.filter(|_| m.starts_with("keyboard.")) {
            permit(
                doc["editable"] == true,
                "Focus the requested editable field.",
            )?;
            let focused = format!(":is({selector}):focus");
            let rect = c.query(Query::Rect, Some(t), Some(focused), None)?;
            permit(rect.is_object(), "The requested field lost focus.")?;
        }
        document = field(&doc, "document")?.to_owned();
        if !expected.is_null() {
            permit(
                expected["target_id"] == c.target(t) && expected["document"] == document,
                "Browser target changed before input.",
            )?;
        }
        if let Some(pos) = point {
            let xy = viewport(w, &doc)?.page_point(pos)?;
            let hit = c.query(Query::Guard, Some(t), selector.map(String::from), Some(xy))?;
            validate_doc(cfg, t, &hit, m)?;
            permit(
                selector.is_none() || hit["matches"] == true,
                "Control is obscured or changed.",
            )?;
            permit(hit["document"] == document, "Document changed.")?;
        }
    } else if website(cfg, &t.url) {
        // Full Access also supports browser UI (including the URL field).
        let doc = c.query(Query::Guard, Some(t), None, None)?;
        permit(doc["url"] == t.url, "The selected page changed.")?;
        document = field(&doc, "document")?.to_owned();
    }
    fresh(cfg, &c, w, t.id)?;
    if let Some((x, y)) = point {
        native::verify_browser_point(w, x, y)?;
    }
    Ok((c.generation, t.id, document))
}
pub(super) fn input(cfg: &Settings, root: &Path, m: &str, p: &Value) -> Result<Value> {
    let mut anchor = None;
    let mut recipient = None;
    let mut arrived = false;
    let mut traveling = p["browser_target"].clone();
    if let Some(obj) = traveling.as_object_mut() {
        obj.remove("selector");
    }
    native::checked_input(m, p, |point| {
        let w = native::active()?;
        permit(
            p["focus_pid"].is_null() || p["focus_pid"] == w["pid"],
            "Application lost focus.",
        )?;
        let path = access::identity(&w)?;
        let browser = access::is_browser(&path, cfg);
        if let Some((x, y)) = point {
            let pid = native::pointer_owner(x, y)?;
            if w["pid"] != pid {
                let other = catalog::process(pid).context("Unknown pointer owner")?;
                permit(
                    !browser && cfg.full() && !access::is_browser(&other, cfg),
                    "Focus the target browser window before input.",
                )?;
            }
        }
        if let Some(prev) = &recipient {
            permit(prev == &w["id"], "Input recipient changed.")?;
        } else {
            recipient = Some(w["id"].clone())
        }
        if browser {
            // Check every waypoint against the tab and document. Only the
            // destination and actual press must hit the requested control.
            if let Some(pos) = point
                && p["browser_target"]["selector"].is_string()
            {
                arrived |= pos == (native::integer(p, "x")?, native::integer(p, "y")?);
            }
            let target = if point.is_some() && !arrived {
                &traveling
            } else {
                &p["browser_target"]
            };
            let binding = browser_input(cfg, root, &w, m, point, target)?;
            if let Some(previous) = &anchor {
                permit(previous == &binding, "Browser target changed during input.")?
            } else {
                anchor = Some(binding)
            }
        } else {
            permit(
                anchor.is_none() && p["browser_target"].is_null(),
                "Browser lost focus.",
            )?;
            if !cfg.full() {
                Settings::at(root)?.check_policy(Some(&cfg.policy_id()))?;
                permit(cfg.allows_path(&path), "Application access denied.")?;
                if let Some((x, y)) = point {
                    native::verify_point(&w, x, y)?;
                }
            }
        }
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zen_waits_for_tab_creation_after_floating_address_bar() {
        let mut t = Tab {
            id: 5,
            window: 1,
            index: 2,
            active: true,
            focused: true,
            url: "https://example.org/".into(),
            title: "".into(),
            bounds: [0.; 4],
            zoom: 1.,
        };
        let before = [t.clone()];
        assert_eq!(
            transition("zen", &before, &t, false, false),
            NewTab::Waiting
        );
        assert_eq!(
            transition("chrome", &before, &t, false, true),
            NewTab::Waiting
        );
        assert_eq!(
            transition("zen", &before, &t, false, true),
            NewTab::Floating
        );
        assert_eq!(transition("zen", &before, &t, true, true), NewTab::Waiting);
        t.id += 1;
        assert_eq!(
            transition("zen", &before, &t, false, false),
            NewTab::Created
        );
    }
    #[test]
    fn rectangles_round_trip_with_scaling_and_sidebar() {
        let viewport = Viewport {
            x: -1200.,
            y: 120.,
            width: 1000.,
            height: 700.,
            sx: 1.25,
            sy: 1.25,
        };
        let rect = viewport.screen_rect(&json!({"x":80,"y":32,"width":120,"height":16}));
        assert_eq!(rect, json!({"x":-1100.,"y":160.,"width":150.,"height":20.}));
        assert_eq!(viewport.page_point((-1100, 160)).unwrap(), [80., 32.]);
        assert!(viewport.page_point((-1100, 40)).is_err());
    }
    #[test]
    fn rejects_dom_actions() {
        for script in [
            "a.click()",
            "document.title;fetch('/')",
            "document.location='x'",
            "eval('1')",
        ] {
            assert!(operation(&json!({"script":script})).is_err())
        }
        assert!(operation(&json!({"script":"document.title"})).is_ok());
        assert!(operation(&json!({"port":8000})).is_err());
    }
    #[test]
    fn guarded_page_requires_matching_live_origin() {
        let cfg = Settings {
            access: "limited".into(),
            allowed_sites: vec!["example.org".into()],
            ..Settings::default()
        };
        let mut t = Tab {
            id: 5,
            window: 1,
            index: 2,
            active: true,
            focused: true,
            url: "https://example.org/".into(),
            title: "".into(),
            bounds: [0.; 4],
            zoom: 1.,
        };
        let mut doc = json!({"url":t.url,"focused":true,"ready":true,"hit":true,"frame":false,"editable":true});
        assert!(validate_doc(&cfg, &t, &doc, "keyboard.type").is_ok());
        for key in ["focused", "ready", "hit", "editable"] {
            doc[key] = json!(false);
            assert!(validate_doc(&cfg, &t, &doc, "keyboard.type").is_err());
            doc[key] = json!(true);
        }
        for url in [
            "https://example.org.evil/",
            "http://example.org/",
            "about:blank",
            "chrome://settings",
            "https://example.org:1234/",
        ] {
            t.url = url.to_owned();
            doc["url"] = json!(url);
            assert!(validate_doc(&cfg, &t, &doc, "mouse.click").is_err())
        }
    }
}
