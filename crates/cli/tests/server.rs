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
            .env("COMPUTE_SERVER_TOKEN", "test-secret")
            .env("COMPUTE_LOG", "off")
            .args(["serve", "--listen", &port.to_string()]);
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
                .get(format!("{}/v1/health", server.addr))
                .bearer_auth("test-secret")
                .send()
            {
                assert_eq!(r.status(), 200);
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
        s.post("/v1/apps/app/commands/echo", json!({"message":"hello"}))["data"]["result"]["message"],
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
