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
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let mut cmd = cli();
        if multi {
            std::fs::write(
                home.path().join("config.toml"),
                "[apps]\nfirst='tests/lua/app-basic.lua'\nsecond='tests/lua/app-secondary.lua'\n",
            )
            .unwrap();
        }
        cmd.env("COMPUTE_HOME", home.path())
            .env("COMPUTE_READY_FILE", home.path().join("server.ready"))
            .env("COMPUTE_SERVER_TOKEN", "test-secret")
            .env("COMPUTE_LOG", "off")
            .args(["server", "start", "--listen", &port.to_string()]);
        if !multi {
            cmd.arg("tests/lua/app-basic.lua");
        }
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
                .bearer_auth("test-secret")
                .send()
            {
                assert_eq!(r.status(), 200);
                assert!(server.home.path().join("server.ready").is_file());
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
