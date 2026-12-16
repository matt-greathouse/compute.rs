use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::TempDir;

struct Sandbox(TempDir);
impl Sandbox {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn root(&self) -> &Path {
        self.0.path()
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_compute"));
        c.env("COMPUTE_HOME", self.root())
            .env("COMPUTE_LOG", "off")
            .env_remove("COMPUTE_TOKEN")
            .env_remove("COMPUTE_SESSION")
            .arg("--json")
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
        c
    }
    fn request(&self, args: &[&str]) -> Value {
        let out = self.cmd().args(args).output().unwrap();
        let v: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {out:?}"));
        assert_eq!(v["ok"] == true, out.status.success(), "{args:?} {v}");
        v
    }
    fn run(&self, args: &[&str]) -> Value {
        let r = self.request(args);
        assert_eq!(r["ok"], true, "{args:?}: {r}");
        r["data"].clone()
    }
    fn wait(&self, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            let r = self.run(&["operation", "get", id]);
            if ready(&r) {
                return r;
            }
            assert!(
                t.elapsed() < Duration::from_secs(15),
                "operation stalled: {r}"
            );
            sleep(Duration::from_millis(50))
        }
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        if self.root().join("daemon.id").exists() || self.root().join("daemon.sock").exists() {
            let _ = self.cmd().args(["daemon", "stop"]).output();
        }
    }
}
macro_rules! fixture {
    ($id:ident,$name:literal,$path:literal,$expected:expr) => {
        #[test]
        fn $id() {
            let env = Sandbox::new();
            let data = env.run(&[
                "run",
                concat!("tests/lua/", $name, ".lua"),
                "--dry-run",
                "--var",
                "project_code=sample",
            ]);
            assert_eq!(
                data["result"].pointer($path),
                Some(&json!($expected)),
                "{}",
                data["result"]
            );
        }
    };
}
fixture!(
    open_url,
    "browser-open-dry-run",
    "/default_new_window",
    true
);
fixture!(
    only_rect,
    "click-box-rect-only-dry-run",
    "/has_target",
    false
);
fixture!(park, "click-park-dry-run", "/park_before_click", true);
fixture!(
    desktop_agent,
    "desktop-agent-tools-dry-run",
    "/activate_ok",
    true
);
fixture!(
    desktop_app,
    "desktop-app-tools-dry-run",
    "/array_click_ok",
    true
);
fixture!(dry_run, "dry-run", "/steps", 4);
fixture!(split, "image-split-dry-run", "/chunk_height", 128);
fixture!(chat, "llm-chat-aliases-dry-run", "/timeout_ms", 1234);
fixture!(
    defaults,
    "llm-openrouter-defaults-dry-run",
    "/api_key_is_nil",
    true
);
fixture!(
    agent,
    "micro-agent-dry-run",
    "/first_tool_choice",
    "required"
);
fixture!(
    runtime,
    "micro-agent-runtime-dry-run",
    "/timeout_code",
    "runtime_timeout"
);
fixture!(
    vision,
    "micro-agent-screenshot-image-dry-run",
    "/image_type",
    "image_path"
);
fixture!(
    strict,
    "micro-agent-strict-tool-calls-dry-run",
    "/invalid_args/code",
    "invalid_input"
);
fixture!(
    click_count,
    "mouse-click-count-dry-run",
    "/up_click_count",
    2
);
fixture!(mouse, "mouse-click-dry-run", "/button", "right");
fixture!(
    permission,
    "permissions-open-settings-dry-run",
    "/open_method",
    "open_permissions"
);
fixture!(press, "press-hold-dry-run", "/hold_ms", 250);
fixture!(region, "screenshot-region-dry-run", "/height", 200);
fixture!(
    cluster,
    "scroll-cluster-dry-run",
    "/second_max_scroll_gesture_delta",
    140
);
fixture!(
    scroll,
    "scroll-no-humanize-dry-run",
    "/first_humanize",
    false
);
fixture!(anchor, "scroll-read-anchor-dry-run", "/at_offset_y", 4);
fixture!(
    managed_reuse,
    "managed-browser-reuse",
    "/bootstrap_calls",
    1
);
fixture!(
    managed_proxy,
    "managed-browser-proxy-auth",
    "/target_id",
    "target-1"
);
#[test]
fn probe() {
    let r = Sandbox::new().run(&[
        "run",
        "tests/lua/micro-agent-tool-call-probe.lua",
        "--dry-run",
    ]);
    assert!(r["result"]["baseline"].is_object())
}
#[test]
fn native_batch() {
    let env = Sandbox::new();
    for name in ["batch-temp-cleanup", "ping", "temp-capture"] {
        env.run(&["run", &format!("tests/lua/{name}.lua")]);
    }
    assert_eq!(env.run(&["session", "status"])["active"], false)
}
#[test]
fn rejects_missing_provider() {
    let env = Sandbox::new();
    let v = env.run(&["run", "tests/lua/allow-error.lua"]);
    assert_eq!(v["result"]["ok"], false);
    let r = env.request(&["run", "tests/lua/named-batch-error.lua"]);
    assert!(r["error"].as_str().unwrap().contains("needs-key"))
}
#[test]
fn schema() {
    let e = Sandbox::new();
    for path in [
        "desktop",
        "tests/lua/app-secondary.lua",
        "examples/mac/reminders.lua",
    ] {
        assert!(e.run(&["app", "schema", path])["commands"].is_object())
    }
    assert_eq!(
        e.request(&["app", "schema", "tests/lua/app-reserved-command.lua"])["ok"],
        false
    )
}
#[test]
fn echo_and_validation() {
    let e = Sandbox::new();
    let file = "tests/lua/app-basic.lua";
    let v = e.run(&["app", "run", file, "echo", "--message", "hello"]);
    assert_eq!(
        v["result"],
        json!({"message":"hello","count":1,"loud":false})
    );
    assert_eq!(
        e.request(&["app", "run", file, "echo"])["code"],
        "invalid_input"
    );
    assert_eq!(
        e.request(&[
            "app",
            "run",
            file,
            "echo",
            "--message",
            "invalid",
            "--count",
            "10"
        ])["ok"],
        false
    )
}
#[test]
fn artifacts() {
    let e = Sandbox::new();
    let v = e.run(&["app", "run", "tests/lua/app-artifact.lua", "write"]);
    let p = PathBuf::from(v["result"]["path"].as_str().unwrap());
    // On macOS the temporary directory may point through /var to /private/var.
    let root = e.root().canonicalize().unwrap();
    let resolved = p.canonicalize().unwrap();
    assert!(resolved.starts_with(&root), "{resolved:?} escaped {root:?}");
    assert_ne!(v["result"]["path"], v["result"]["secondPath"]);
    assert!(p.is_file());
}
#[test]
fn deferred() {
    let env = Sandbox::new();
    let path = env.root().join("cleanup");
    env.run(&[
        "run",
        "tests/lua/defer.lua",
        "--var",
        &format!("path={}", path.display()),
    ]);
    assert_eq!(std::fs::read_to_string(path).unwrap().trim(), "cleanup");
}
#[test]
fn approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "app",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--async",
        "--message",
        "test",
    ]);
    let id = r["id"].as_str().unwrap();
    let state = e.wait(id, |s| s["approval"]["status"] == "pending");
    let a = state["approval"]["id"].as_str().unwrap();
    assert_eq!(
        e.request(&["operation", "approve", id, "--approval-id", "other"])["ok"],
        false
    );
    e.run(&[
        "operation",
        "approve",
        id,
        "--approval-id",
        a,
        "--note",
        "fine",
    ]);
    e.wait(id, |s| s["status"] != "running");
    assert_eq!(
        e.run(&["operation", "result", id])["result"]["note"],
        "fine"
    );
    assert_eq!(e.run(&["session", "status"])["active"], false)
}
#[test]
fn cancel() {
    let e = Sandbox::new();
    let r = e.run(&[
        "app",
        "run",
        "tests/lua/app-basic.lua",
        "slow",
        "--async",
        "--delay",
        "4",
    ]);
    let id = r["id"].as_str().unwrap();
    e.run(&["operation", "cancel", id]);
    let state = e.wait(id, |s| s["status"] != "running");
    assert_eq!(state["status"], "cancelled");
}
#[test]
fn cancel_queued_job_before_it_can_run() {
    let e = Sandbox::new();
    let lease = e.run(&["session", "acquire", "--owner", "other"]);
    let job = e.run(&[
        "app",
        "run",
        "tests/lua/app-artifact.lua",
        "write",
        "--async",
    ]);
    let id = job["id"].as_str().unwrap();
    e.run(&["operation", "cancel", id]);
    assert_eq!(
        e.wait(id, |s| s["status"] != "running")["status"],
        "cancelled"
    );
    assert_eq!(e.run(&["session", "status"])["session"]["owner"], "other");
    e.run(&[
        "--token",
        lease["session"]["token"].as_str().unwrap(),
        "session",
        "release",
    ]);
}
#[test]
fn exec_passes_the_lease_through_and_releases() {
    let e = Sandbox::new();
    let result = e.run(&[
        "exec",
        "--",
        env!("CARGO_BIN_EXE_compute"),
        "--json",
        "session",
        "renew",
    ]);
    assert!(result["session"]["token"].is_string());
    assert_eq!(e.run(&["session", "status"])["active"], false);
}
#[test]
fn failed_exec_releases_lease() {
    let e = Sandbox::new();
    assert_eq!(
        e.request(&["exec", "--", "nonexistent-compute-command"])["ok"],
        false
    );
    assert_eq!(e.run(&["session", "status"])["active"], false);
}
#[test]
fn sync_approval_fails_promptly() {
    let e = Sandbox::new();
    let response = e.request(&[
        "app",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--message",
        "demo",
    ]);
    assert_eq!(response["code"], "approval_requires_async", "{response}");
}
#[test]
fn deny_prevents_later_approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "app",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--async",
        "--message",
        "demo",
    ]);
    let id = r["id"].as_str().unwrap();
    let state = e.wait(id, |s| s["approval"]["status"] == "pending");
    let a = state["approval"]["id"].as_str().unwrap();
    e.run(&[
        "operation",
        "deny",
        id,
        "--approval-id",
        a,
        "--note",
        "Rejected",
    ]);
    assert_eq!(
        e.request(&["operation", "approve", id, "--approval-id", a])["ok"],
        false
    );
    let response = e.request(&["operation", "result", id, "--wait", "10"]);
    assert_eq!(response["code"], "approval_denied", "{response}");
    assert_eq!(e.run(&["session", "status"])["active"], false);
}
#[test]
fn cancellation_during_approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "app",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--async",
        "--message",
        "demo",
    ]);
    let id = r["id"].as_str().unwrap();
    let state = e.wait(id, |s| s["approval"]["status"] == "pending");
    let a = state["approval"]["id"].as_str().unwrap();
    e.run(&["operation", "cancel", id]);
    assert_eq!(
        e.request(&["operation", "approve", id, "--approval-id", a])["ok"],
        false
    );
    let cancelled = e.run(&["operation", "get", id, "--wait", "10"]);
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["cancelRequested"], true);
    assert_eq!(e.run(&["session", "status"])["active"], false);
}
#[test]
fn command_log_and_trace_redact_api_keys() {
    let e = Sandbox::new();
    let log = e.root().join("actions.log");
    let run = e
        .cmd()
        .env("COMPUTE_LOG", "on")
        .env("COMPUTE_LOG_FILE", &log)
        .args([
            "app",
            "run",
            "tests/lua/app-basic.lua",
            "echo",
            "--message",
            "demo",
            "--api-key",
            "secret-test-value",
        ])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert!(run.status.success(), "{v}");
    let id = v["data"]["operationId"].as_str().unwrap();
    let trace = e.root().join("operations").join(id).join("trace.jsonl");
    for file in [log, trace] {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("redacted"));
        assert!(!text.contains("secret-test-value"));
    }
}
#[test]
fn config_init_preserves_existing_settings() {
    let e = Sandbox::new();
    e.run(&["config", "init"]);
    let p = e.root().join("config.toml");
    std::fs::write(&p, "theme='dark'").unwrap();
    assert_eq!(e.request(&["config", "init"])["ok"], false);
    assert_eq!(e.run(&["config", "show"])["theme"], "dark");
}
