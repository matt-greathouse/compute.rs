use super::*;
use reqwest::Url;
use std::{io::Read, net::TcpStream, process::Command};
use tungstenite::Message;

use native::catalog;
fn inspect(script: &str) -> Result<()> {
    ensure!(
        !script.trim().is_empty() && script.len() <= 64000,
        "invalid inspection"
    );
    let lower = script.to_lowercase().replace(char::is_whitespace, "");
    ensure!(
        ![
            ".click(",
            "dispatchevent(",
            ".focus(",
            ".submit(",
            ".value=",
            ".innerhtml=",
            ".outerhtml=",
            ".setattribute(",
            ".remove(",
            ".append(",
            ".scroll",
            "fetch(",
            "xmlhttprequest",
            "navigator.clipboard",
            "location=",
            ".href=",
            "eval("
        ]
        .iter()
        .any(|s| lower.contains(s)),
        "only read-only inspection is available"
    );
    Ok(())
}
fn eval(endpoint: &str, port: u16, script: &str) -> Result<Value> {
    let url = Url::parse(endpoint)?;
    ensure!(
        url.scheme() == "ws"
            && url.port() == Some(port)
            && url.path().starts_with("/devtools/page/"),
        "invalid local page endpoint"
    );
    let tcp = TcpStream::connect(("127.0.0.1", port))?;
    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
    let (mut sock, _) = tungstenite::client(endpoint, tcp)?;
    sock.send(Message::text(json!({"id":1,"method":"Runtime.evaluate","params":{"expression":script,"returnByValue":true,"throwOnSideEffect":true,"timeout":3000}}).to_string()))?;
    loop {
        let msg = sock.read()?;
        if !msg.is_text() {
            continue;
        }
        let v: Value = serde_json::from_str(msg.to_text()?)?;
        if v["id"] == 1 {
            ensure!(
                v["error"].is_null() && v["result"]["exceptionDetails"].is_null(),
                "inspection rejected or failed"
            );
            return Ok(v["result"]["result"]["value"].clone());
        }
    }
}
pub fn run(method: &str, p: &Value, root: &Path) -> Result<Value> {
    let cfg = Settings::at(root)?;
    let id = p["browser"].as_str().unwrap_or(&cfg.browser);
    let profile = p["profile"].as_str().unwrap_or(&cfg.browser_profile);
    ensure!(valid_name(profile), "invalid profile");
    permit(
        cfg.enabled(id) && catalog::BROWSERS.contains(&id),
        "Unsupported or disabled browser",
    )?;
    let path = catalog::executable(&cfg, id).context("Browser not installed")?;
    let dir = root.join("browsers").join(id).join(profile);
    private_dir(&dir)?;
    let mut cmd = Command::new(path);
    if !catalog::chromium(id) {
        cmd.arg("-profile").arg(&dir);
    } else {
        cmd.arg(format!("--user-data-dir={}", dir.display()))
            .arg("--no-first-run");
        if !cfg.proxy.is_empty() {
            cmd.arg(format!("--proxy-server={}", cfg.proxy));
        }
    }
    if method == "browser.open" {
        if catalog::chromium(id) {
            cmd.arg("--remote-debugging-port=0");
        }
        let text = field(p, "url")?;
        ensure!(
            !text.chars().any(char::is_control)
                && matches!(Url::parse(text)?.scheme(), "https" | "http"),
            "http(s) URL required"
        );
        if p["new_window"] == true {
            cmd.arg("--new-window");
        }
        let c = cmd.arg(text).spawn()?;
        return Ok(json!({"pid":c.id(),"url":text,"browser":id}));
    }
    ensure!(
        catalog::chromium(id) && p["read_only"] != false,
        "read-only Chromium inspection required"
    );
    let script = field(p, "script")?;
    inspect(script)?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(750))
        .build()?;
    let start = Instant::now();
    let mut pid = read_pid(&dir);
    let mut started = false;
    let (port, tabs) = loop {
        let port = p["port"]
            .as_u64()
            .and_then(|x| u16::try_from(x).ok())
            .filter(|n| *n > 0)
            .or_else(|| {
                std::fs::read_to_string(dir.join("DevToolsActivePort"))
                    .ok()?
                    .lines()
                    .next()?
                    .parse()
                    .ok()
            });
        if let Some(port) = port
            && let Ok(r) = client
                .get(format!("http://127.0.0.1:{port}/json/list"))
                .send()
            && let Ok(tabs) = serde_json::from_reader::<_, Vec<Value>>(r.take(4_194_304))
        {
            break (port, tabs);
        }
        ensure!(
            p["launch"] != false && start.elapsed().as_secs() < 8,
            "managed browser not available"
        );
        if !started {
            let c = cmd
                .args(["--remote-debugging-port=0", "about:blank"])
                .spawn()?;
            pid = Some(c.id());
            std::fs::write(dir.join("compute.pid"), c.id().to_string())?;
            started = true
        }
        sleep(Duration::from_millis(100));
    };
    for t in tabs.iter().filter(|t| t["type"] == "page") {
        if ["target_id", "browser_context_id"].iter().any(|k| {
            p[k].as_str().is_some_and(|v| {
                !v.is_empty()
                    && t[if *k == "target_id" {
                        "id"
                    } else {
                        "browserContextId"
                    }] != v
            })
        }) {
            continue;
        }
        if !t["url"]
            .as_str()
            .unwrap_or("")
            .starts_with(p["target_url_prefix"].as_str().unwrap_or(""))
            || !t["title"]
                .as_str()
                .unwrap_or("")
                .contains(p["target_title"].as_str().unwrap_or(""))
        {
            continue;
        }
        let socket = field(t, "webSocketDebuggerUrl")?;
        if p["target_focused"] == true && eval(socket, port, "document.hasFocus()")? != true {
            continue;
        }
        let value = eval(socket, port, script)?;
        return Ok(
            json!({"value":value,"browser":id,"profile":profile,"managed":true,"launched":started,"target_id":t["id"],"target_url":t["url"],"target_title":t["title"],"port":port,"browser_pid":pid,"proxy_configured":!cfg.proxy.is_empty()}),
        );
    }
    bail!("no matching page")
}
fn read_pid(dir: &Path) -> Option<u32> {
    std::fs::read_to_string(dir.join("compute.pid"))
        .ok()?
        .parse()
        .ok()
}
#[test]
fn rejects_dom_actions() {
    for s in [
        "a.click()",
        "t.dispatchEvent(x)",
        "t.value = 'a'",
        "location = url",
    ] {
        assert!(inspect(s).is_err())
    }
    assert!(inspect("document.title").is_ok())
}

fn pages(dir: &Path) -> Result<(u16, Vec<Value>)> {
    let port = std::fs::read_to_string(dir.join("DevToolsActivePort"))?
        .lines()
        .next()
        .context("missing port")?
        .parse::<u16>()?;
    let response = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(1))
        .build()?
        .get(format!("http://127.0.0.1:{port}/json/list"))
        .send()?;
    let mut tabs: Vec<Value> = serde_json::from_reader(response.take(4_194_304))?;
    tabs.retain(|t| t["type"] == "page");
    Ok((port, tabs))
}
fn permitted(cfg: &Settings, tab: &Value) -> bool {
    cfg.full() || tab["url"].as_str().is_some_and(|url| cfg.allows_site(url))
}
pub fn limited_open(cfg: &Settings, p: &Value, root: &Path) -> Result<Value> {
    permit(
        cfg.allows_site(field(p, "url")?),
        "Only allowed HTTPS websites can be opened.",
    )?;
    let id = p["browser"]
        .as_str()
        .map(String::from)
        .or_else(|| catalog::browser_for(cfg))
        .context("Install a managed Chromium browser")?;
    let url = field(p, "url")?;
    permit(
        cfg.enabled(&id) && catalog::chromium(&id) && cfg.allows_site(url),
        "Choose an allowed HTTPS website and a compatible managed browser.",
    )?;
    let path = catalog::executable(cfg, &id).context("Browser not installed")?;
    control(cfg, &id, "open_url", p, root, &path)
}
fn browser_focus(path: &Path) -> Result<()> {
    let w = native::windows()?
        .into_iter()
        .find(|w| {
            w["pid"]
                .as_u64()
                .and_then(|id| catalog::process(id as u32))
                .as_deref()
                == Some(path)
        })
        .context("No browser window found")?;
    native::execute("window.activate", &json!({"id":w["id"]}))?;
    let start = Instant::now();
    loop {
        if native::active().is_ok_and(|w| {
            w["pid"]
                .as_u64()
                .and_then(|pid| catalog::process(pid as u32))
                .as_deref()
                == Some(path)
        }) {
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(3),
            "Browser lost focus"
        );
        sleep(Duration::from_millis(40));
    }
}
pub fn control(
    cfg: &Settings,
    id: &str,
    action: &str,
    p: &Value,
    root: &Path,
    path: &Path,
) -> Result<Value> {
    let mut dir = root.join("browsers").join(id).join(&cfg.browser_profile);
    if !cfg.full() {
        dir = dir.join("limited")
    }
    if matches!(action, "launch" | "open_url" | "new_tab") {
        let url = if action == "open_url" {
            field(p, "url")?
        } else {
            "about:blank"
        };
        if action == "open_url" {
            ensure!(
                !url.chars().any(char::is_control)
                    && matches!(Url::parse(url)?.scheme(), "https" | "http"),
                "Expected a web URL"
            );
            permit(
                cfg.full() || catalog::chromium(id) && cfg.allows_site(url),
                "Website is not allowed.",
            )?;
        }
        private_dir(&dir)?;
        let mut cmd = Command::new(path);
        if catalog::chromium(id) {
            cmd.arg(format!("--user-data-dir={}", dir.display()))
                .args(["--no-first-run", "--remote-debugging-port=0"]);
            if !cfg.proxy.is_empty() {
                cmd.arg(format!("--proxy-server={}", cfg.proxy));
            }
        } else {
            cmd.arg("-profile").arg(&dir);
        }
        if action == "new_tab" && !catalog::chromium(id) {
            cmd.arg("-new-tab");
        }
        let verify = !cfg.full() && action == "open_url";
        let before = if verify {
            pages(&dir).map(|(_, tabs)| tabs).unwrap_or_default()
        } else {
            vec![]
        };
        Settings::at(root)?.check_policy(Some(&cfg.policy_id()))?;
        let child = cmd.arg(url).spawn()?;
        if verify {
            let start = Instant::now();
            loop {
                Settings::at(root)?.check_policy(Some(&cfg.policy_id()))?;
                if let Ok(Some((target_id, host))) = focused_site(cfg, &dir)
                    && !before.iter().any(|t| t["id"] == target_id)
                {
                    return Ok(json!({"browser":id,"target_id":target_id,"host":host}));
                }
                permit(
                    start.elapsed() < Duration::from_secs(10),
                    "Cannot verify the final website. Check the active tab and website permissions.",
                )?;
                sleep(Duration::from_millis(100));
            }
        }
        return Ok(json!({"browser":id,"pid":child.id(),"requested":url}));
    }
    if matches!(action, "list_tabs" | "activate_tab") {
        let (port, tabs) = pages(&dir)?;
        let mut result = vec![];
        for t in &tabs {
            if !permitted(cfg, t) {
                continue;
            }
            result.push(json!({"target_id":t["id"],"url":t["url"],"title":t["title"]}));
        }
        if action == "list_tabs" {
            return Ok(json!({"tabs":result}));
        }
        let target = field(p, "target_id")?;
        permit(
            result.iter().any(|t| t["target_id"] == target),
            "Tab unavailable or website access denied.",
        )?;
        permit(
            cfg.full() || tabs.iter().all(|t| permitted(cfg, t)),
            "Close other sites before switching tabs.",
        )?;
        browser_focus(path)?;
        for _ in 0..=tabs.len() {
            Settings::at(root)?.check_policy(Some(&cfg.policy_id()))?;
            let (_, current) = pages(&dir)?;
            permit(
                cfg.full() || current.iter().all(|t| permitted(cfg, t)),
                "Website access changed.",
            )?;
            let focused = current.iter().find(|t| {
                t["webSocketDebuggerUrl"].as_str().is_some_and(|socket| {
                    eval(socket, port, "document.hasFocus()").is_ok_and(|v| v == true)
                })
            });
            let t = focused.context("Focus a managed browser window")?;
            if t["id"] == target {
                return Ok(json!({"target_id":target}));
            }
            let w = native::active()?;
            permit(
                w["pid"]
                    .as_u64()
                    .and_then(|v| catalog::process(v as u32))
                    .as_deref()
                    == Some(path),
                "Browser lost focus",
            )?;
            native::execute("keyboard.press", &json!({"keys":"ctrl+tab"}))?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(500)
                && eval(
                    field(t, "webSocketDebuggerUrl")?,
                    port,
                    "document.hasFocus()",
                )
                .is_ok_and(|v| v == true)
            {
                sleep(Duration::from_millis(25))
            }
        }
        bail!("The tab is in another window")
    }
    browser_focus(path)?;
    if action == "focus" {
        return Ok(json!({"focused":id}));
    }
    cfg.require_full()?;
    let keys = match action {
        "back" => {
            if cfg!(target_os = "macos") {
                "Cmd+["
            } else {
                "Alt+Left"
            }
        }
        "forward" => {
            if cfg!(target_os = "macos") {
                "Cmd+]"
            } else {
                "Alt+Right"
            }
        }
        "reload" => "primary+r",
        _ => bail!("Unsupported browser action"),
    };
    native::execute("keyboard.press", &json!({"keys":keys}))
}

// A title or a matching process alone cannot identify a site. Resolve only the
// focused document in Compute's profile and check its live origin again.
fn focused_site(cfg: &Settings, dir: &Path) -> Result<Option<(String, String)>> {
    let (port, tabs) = pages(dir)?;
    for tab in tabs.iter().take(40) {
        if !cfg.allows_site(tab["url"].as_str().unwrap_or("")) {
            continue;
        }
        let socket = field(tab, "webSocketDebuggerUrl")?;
        let Ok(page) = eval(
            socket,
            port,
            "document.hasFocus() && document.readyState !== 'loading' ? location.href : null",
        ) else {
            continue;
        };
        if let Some(url) = page.as_str()
            && cfg.allows_site(url)
            && let Some(host) = Url::parse(url)?.domain()
        {
            return Ok(Some((field(tab, "id")?.to_string(), host.to_string())));
        }
    }
    Ok(None)
}

pub(super) fn suggestion(cfg: &Settings, path: &Path, root: &Path) -> Option<String> {
    let id = catalog::identify(cfg, path)?;
    if !cfg.enabled(&id) {
        return None;
    }
    if catalog::chromium(&id) && !cfg.apps.is_empty() {
        let mut dir = root.join("browsers").join(&id).join(&cfg.browser_profile);
        if !cfg.full() {
            dir = dir.join("limited")
        }
        if let Ok(Some((_, host))) = focused_site(cfg, &dir)
            && let Some(app) = catalog::discover(cfg)
                .into_values()
                .find(|a| a.available && a.hosts.contains(&host))
        {
            return Some(app.id);
        }
    }
    cfg.allows_path(path).then_some(id)
}

#[test]
fn redirected_tabs_are_filtered_by_final_host() {
    let cfg = Settings {
        access: "limited".into(),
        allowed_sites: vec!["example.org".into()],
        ..Settings::default()
    };
    assert!(permitted(&cfg, &json!({"url":"https://example.org/"})));
    for url in [
        "https://other.org/",
        "https://example.org.evil.invalid",
        "about:blank",
        "chrome://settings",
    ] {
        assert!(!permitted(&cfg, &json!({"url":url})));
    }
}
