use super::*;
use reqwest::Url;
use std::{io::Read, net::TcpStream, process::Command};
use tungstenite::Message;

fn executable(id: &str) -> Result<PathBuf> {
    let name = match id {
        "chrome" => "chrome",
        "edge" => "msedge",
        "firefox" => "firefox",
        "brave" => "brave",
        "chromium" => "chromium",
        _ => bail!("unsupported browser"),
    };
    #[cfg(windows)]
    {
        let sub = match id {
            "chrome" => r"Google\Chrome\Application",
            "edge" => r"Microsoft\Edge\Application",
            "firefox" => "Mozilla Firefox",
            "brave" => r"BraveSoftware\Brave-Browser\Application",
            _ => "Chromium",
        };
        for k in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(k) {
                let p = PathBuf::from(base).join(sub).join(format!("{name}.exe"));
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let bundle = match id {
            "chrome" => "Google Chrome",
            "edge" => "Microsoft Edge",
            "brave" => "Brave Browser",
            "firefox" => "Firefox",
            _ => "Chromium",
        };
        let path = PathBuf::from(format!(
            "/Applications/{bundle}.app/Contents/MacOS/{bundle}"
        ));
        if path.is_file() {
            return Ok(path);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if id == "chrome" {
            return Ok("google-chrome".into());
        }
        if id == "edge" {
            return Ok("microsoft-edge".into());
        }
    }
    Ok(PathBuf::from(name))
}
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
    let path = executable(id)?;
    let dir = root.join("browsers").join(id).join(profile);
    private_dir(&dir)?;
    let mut cmd = Command::new(path);
    if id == "firefox" {
        cmd.arg("-profile").arg(&dir);
    } else {
        cmd.arg(format!("--user-data-dir={}", dir.display()))
            .arg("--no-first-run");
        if !cfg.proxy.is_empty() {
            cmd.arg(format!("--proxy-server={}", cfg.proxy));
        }
    }
    if method == "browser.open" {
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
        id != "firefox" && p["read_only"] != false,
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
