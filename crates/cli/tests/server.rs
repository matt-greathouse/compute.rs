use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

struct Live {
    process: Child,
    addr: String,
    home: tempfile::TempDir,
    client: Client,
}
fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_compute"));
    c.current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    c
}
impl Live {
    fn start(multi: bool) -> Self {
        Self::start_with_token(multi, "test-secret")
    }
    fn start_with_token(multi: bool, token: &str) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let mut cmd = cli();
        let apps = if multi {
            "first='tests/lua/app-basic.lua'\nsecond='tests/lua/app-secondary.lua'"
        } else {
            "app='tests/lua/app-basic.lua'"
        };
        std::fs::write(
            home.path().join("config.toml"),
            format!("access='full'\n[apps]\n{apps}\n"),
        )
        .unwrap();
        cmd.env("COMPUTE_HOME", home.path())
            .env("COMPUTE_SERVER_TOKEN", token)
            .env("COMPUTE_LOG", "off")
            .args(["server", "start", "--listen", &port.to_string()]);
        let mut server = Self {
            process: cmd.stdin(Stdio::null()).spawn().unwrap(),
            addr: format!("http://{port}"),
            home,
            client: Client::builder()
                .timeout(Duration::from_secs(8))
                .no_proxy()
                .build()
                .unwrap(),
        };
        let start = Instant::now();
        loop {
            if let Ok(r) = server
                .client
                .get(format!("{}/v2/health", server.addr))
                .bearer_auth(token)
                .send()
            {
                assert_eq!(r.status(), 200);
                let status = compute_core::service::status(server.home.path()).unwrap();
                assert_eq!(status["status"], "running");
                assert_eq!(status["listen"], port.to_string());
                assert_eq!(
                    status["auth"],
                    if token.is_empty() {
                        "none"
                    } else {
                        "environment"
                    }
                );
                assert!(!status.to_string().contains("test-secret"));
                break;
            }
            assert!(
                server.process.try_wait().unwrap().is_none() && start.elapsed().as_secs() < 10,
                "server failed to start"
            );
            sleep(Duration::from_millis(50))
        }
        server
    }
    fn get(&self, path: &str) -> reqwest::blocking::Response {
        self.client
            .get(format!("{}{path}", self.addr))
            .bearer_auth("test-secret")
            .send()
            .unwrap()
    }
    fn post(&self, path: &str, msg: Value) -> Value {
        self.client
            .post(format!("{}{path}", self.addr))
            .bearer_auth("test-secret")
            .json(&msg)
            .send()
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .unwrap()
    }
    fn rpc(&self, m: &str, p: Value) -> Value {
        let r = self.post(
            "/mcp",
            json!({"jsonrpc":"2.0","id":11,"method":m,"params":p}),
        );
        assert_eq!(r["id"], 11);
        assert!(r["error"].is_null(), "{r}");
        r["result"].clone()
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = cli()
            .env("COMPUTE_HOME", self.home.path())
            .args(["daemon", "stop"])
            .output();
    }
}
#[test]
fn authenticated_single_app() {
    let s = Live::start(false);
    let url = format!("{}/mcp", s.addr);
    assert_eq!(s.client.get(&url).send().unwrap().status(), 403);
    assert_eq!(
        s.client
            .post(&url)
            .bearer_auth("test-secret")
            .header("Origin", "https://untrusted.example")
            .send()
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        s.client
            .post(&url)
            .bearer_auth("test-secret")
            .header("MCP-Protocol-Version", "bad")
            .send()
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        s.rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["protocolVersion"],
        "2025-06-18"
    );
    assert_eq!(
        s.post("/v2/apps/app/echo", json!({"message":"hello"}))["data"]["result"]["message"],
        "hello"
    );
    let data = s.rpc(
        "tools/call",
        json!({"name":"app.mcp_result","arguments":{}}),
    );
    assert_eq!(data["structuredContent"]["status"], "ready");
    assert!(!data.to_string().contains("private"));
}
#[test]
fn versioned_routes_and_background_execution() {
    let s = Live::start(false);
    let old = s.get("/v1/apps");
    assert_eq!(old.status(), 404);
    assert_eq!(old.json::<Value>().unwrap()["error"]["code"], "not_found");
    let schema = s.get("/v2/apps/app").json::<Value>().unwrap();
    assert!(schema["data"]["commands"]["echo"].is_object());
    let invalid = s
        .client
        .post(format!("{}/v2/apps/app/echo", s.addr))
        .bearer_auth("test-secret")
        .json(&json!({}))
        .send()
        .unwrap();
    assert_eq!(invalid.status(), 422);
    let failure = invalid.json::<Value>().unwrap();
    assert!(failure["error"]["message"].is_string());
    assert!(failure["error"]["details"].is_object());
    let job = s.post("/v2/apps/app/echo?async=true", json!({"message":"ready"}));
    let id = job["data"]["id"].as_str().unwrap();
    let path = format!("/v2/operations/{id}");
    let start = Instant::now();
    loop {
        let state = s.get(&path).json::<Value>().unwrap();
        if state["data"]["status"] != "running" {
            assert_eq!(state["data"]["status"], "completed", "{state}");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        sleep(Duration::from_millis(25));
    }
    let result = s.get(&format!("{path}/result")).json::<Value>().unwrap();
    assert_eq!(result["data"]["result"]["message"], "ready");
}
#[test]
fn aggregate_catalog() {
    let s = Live::start(true);
    let tools = s.rpc("tools/list", json!({}));
    let names: Vec<_> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in ["first.echo", "second.echo", "operation.get"] {
        assert!(names.contains(&n))
    }
    let r = s.rpc(
        "tools/call",
        json!({"name":"second.echo","arguments":{"message":"hi"}}),
    );
    assert_eq!(r["structuredContent"]["message"], "hi");
}

#[test]
fn profile_server_is_unique_and_refreshes_access_without_restart() {
    let mut s = Live::start(false);
    let local = |args: &[&str]| {
        let r = cli()
            .env("COMPUTE_HOME", s.home.path())
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    assert_eq!(local(&["server", "status"])["data"]["pid"], s.process.id());
    assert_eq!(
        local(&["server", "start", "--listen", "127.0.0.1:0"])["ok"],
        false
    );
    assert!(s.get("/v2/apps/app").status().is_success());
    compute_core::atomic(
        &s.home.path().join("config.toml"),
        b"access='limited'\ndisabled_apps=['app']\n[apps]\napp='tests/lua/app-basic.lua'",
    )
    .unwrap();
    let tools = s.rpc("tools/list", json!({}));
    let names = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(names.contains(&"desktop.observe"));
    assert!(!names.contains(&"app.echo"));
    assert!(!names.contains(&"desktop.wait_stable"));
    assert!(!s.get("/v2/apps/app").status().is_success());
    let disabled = s.rpc(
        "tools/call",
        json!({"name":"app.echo","arguments":{"message":"disabled"}}),
    );
    assert_eq!(
        disabled["structuredContent"]["error"]["code"],
        "permission_denied"
    );
    let denied = s
        .client
        .post(format!("{}/v2/apps/app/echo", s.addr))
        .bearer_auth("test-secret")
        .json(&json!({}))
        .send()
        .unwrap();
    assert_eq!(denied.status(), 403);
    assert_eq!(local(&["server", "stop"])["data"]["status"], "stopped");
    assert!(s.process.wait().unwrap().success());
}

#[test]
fn installed_tools_follow_independent_site_and_browser_grants() {
    let s = Live::start(false);
    let root = s.home.path();
    let path = root.join("config.toml");
    let fixture = env!("CARGO_BIN_EXE_compute");
    let names = || {
        s.rpc("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let programs = format!(
        "[executables]\nzen='{fixture}'\nchrome='{fixture}'\nsteam='{fixture}'\ndiscord='{fixture}'"
    );
    compute_core::atomic(&path, format!("access='full'\n{programs}").as_bytes()).unwrap();
    let full = names();
    for tool in [
        "desktop.observe",
        "zen.new_tab",
        "chrome.list_tabs",
        "discord.open_channel",
        "steam.open_library_page",
        "amazon.search",
        "amazon.get_product",
        "amazon.get_reviews",
        "amazon.view_cart",
        "amazon.add_to_cart",
    ] {
        assert!(full.contains(tool), "{tool}");
    }
    compute_core::atomic(
        &path,
        format!("access='limited'\nallowed_sites=['example.org']\n{programs}").as_bytes(),
    )
    .unwrap();
    let sites = names();
    assert!(sites.contains("desktop.open_website"));
    assert!(!sites.contains("amazon.search"));
    compute_core::atomic(
        &path,
        format!("access='limited'\nallowed_sites=['www.amazon.com']\n{programs}").as_bytes(),
    )
    .unwrap();
    let read_only = names();
    assert!(read_only.contains("amazon.view_cart"));
    assert!(!read_only.contains("amazon.add_to_cart"));
    assert!(!sites.contains("chrome.list_tabs"));
    assert!(!sites.contains("zen.new_tab"));
    let limited = compute_core::Settings::at(root).unwrap();
    let detected = compute_platform::catalog::executable(&limited, "zen").unwrap();
    compute_core::atomic(&path,format!("access='limited'\nallowed_apps=['{}']\ndisabled_apps=['steam','chrome','discord']\n{programs}",detected.display()).as_bytes()).unwrap();
    let controls = names();
    assert!(controls.contains("zen.focus"));
    for tool in [
        "desktop.open_website",
        "chrome.list_tabs",
        "zen.open_url",
        "discord.search",
        "steam.launch",
    ] {
        assert!(!controls.contains(tool), "{tool}");
    }
    assert_eq!(
        compute_core::service::status(root).unwrap()["pid"],
        s.process.id()
    );
}

#[test]
fn optional_loopback_authentication() {
    let server = Live::start_with_token(false, "");
    let response = server
        .client
        .get(format!("{}/v2/health", server.addr))
        .send()
        .unwrap();
    assert_eq!(response.status(), 200);
}
