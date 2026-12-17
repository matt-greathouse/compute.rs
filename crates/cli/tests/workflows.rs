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
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("config.toml"), "access='full'").unwrap();
        Self(home)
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
fixture!(amazon_workflows, "amazon", "/verified", true);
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
    "desktop.open_permissions"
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
fn rejects_inline_provider_credentials() {
    let env = Sandbox::new();
    let v = env.run(&["run", "tests/lua/allow-error.lua"]);
    assert_eq!(v["result"]["ok"], false);
    assert_eq!(v["result"]["code"], "invalid_input");
    let r = env.request(&["run", "tests/lua/named-batch-error.lua"]);
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("needs-key")
    )
}
#[test]
fn schema() {
    let e = Sandbox::new();
    for path in [
        "desktop",
        "tests/lua/app-secondary.lua",
        "examples/mac/reminders.lua",
    ] {
        assert!(e.run(&["workflow", "schema", path])["commands"].is_object())
    }
    assert_eq!(
        e.request(&["workflow", "schema", "tests/lua/app-reserved-command.lua"])["ok"],
        false
    )
}
#[test]
fn echo_and_validation() {
    let e = Sandbox::new();
    let file = "tests/lua/app-basic.lua";
    let v = e.run(&["workflow", "run", file, "echo", "--message", "hello"]);
    assert_eq!(
        v["result"],
        json!({"message":"hello","count":1,"loud":false})
    );
    assert_eq!(
        e.request(&["workflow", "run", file, "echo"])["error"]["code"],
        "invalid_input"
    );
    assert_eq!(
        e.request(&[
            "workflow",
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
    let v = e.run(&["workflow", "run", "tests/lua/app-artifact.lua", "write"]);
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
        "workflow",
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
        "workflow",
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
        "workflow",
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
        "workflow",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--message",
        "demo",
    ]);
    assert_eq!(
        response["error"]["code"], "approval_requires_async",
        "{response}"
    );
}
#[test]
fn deny_prevents_later_approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "workflow",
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
    assert_eq!(response["error"]["code"], "approval_denied", "{response}");
    assert_eq!(e.run(&["session", "status"])["active"], false);
}
#[test]
fn cancellation_during_approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "workflow",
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
    assert_eq!(e.run(&["session", "status"])["active"], false, "{state}");
    e.run(&["operation", "cancel", id]);
    assert_eq!(
        e.request(&["operation", "approve", id, "--approval-id", a])["ok"],
        false
    );
    let cancelled = e.run(&["operation", "get", id, "--wait", "10"]);
    assert_eq!(cancelled["status"], "cancelled", "{cancelled}");
    let result = e.request(&["operation", "result", id]);
    assert_eq!(result["error"]["code"], "operation_cancelled", "{result}");
    assert_eq!(cancelled["cancel_requested"], true);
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
            "workflow",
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
    let id = v["data"]["operation_id"].as_str().unwrap();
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
    std::fs::remove_file(e.root().join("config.toml")).unwrap();
    e.run(&["config", "init"]);
    let p = e.root().join("config.toml");
    std::fs::write(&p, "theme='dark'").unwrap();
    assert_eq!(e.request(&["config", "init"])["ok"], false);
    assert_eq!(e.run(&["config", "show"])["theme"], "dark");
}

#[test]
fn json_roundtrip() {
    let data = Sandbox::new().run(&["run", "tests/lua/json-roundtrip.lua", "--dry-run"]);
    assert_eq!(
        data["result"],
        json!({"name":"café🌱","a":[1,null,3],"b":null,"c":[],"d":{}})
    );
}

#[test]
fn params_conflict_in_both_orders() {
    for args in [
        ["--params", "{}", "--delay-ms", "0"],
        ["--delay-ms", "0", "--params", "{}"],
    ] {
        let s = Sandbox::new();
        let mut command = s.cmd();
        let out = command
            .args(["call", "desktop.wait"])
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("params")
                || String::from_utf8_lossy(&out.stderr).contains("params")
        );
    }
}

#[test]
fn health_and_renewal_remain_responsive_during_wait() {
    let s = Sandbox::new();
    let acquired = s.run(&["session", "acquire"]);
    let token = acquired["session"]["token"].as_str().unwrap();
    let mut child = s
        .cmd()
        .args(["--token", token, "desktop", "wait", "--delay-ms", "2000"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // Leave time for the child to submit its blocking action.
    sleep(Duration::from_millis(200));
    let start = Instant::now();
    s.run(&["--no-start", "ping"]);
    let elapsed = start.elapsed();
    s.run(&["--no-start", "--token", token, "session", "renew"]);
    assert!(child.try_wait().unwrap().is_none());
    assert!(child.wait().unwrap().success());
    s.run(&["--token", token, "session", "release"]);
    assert!(elapsed < Duration::from_millis(250), "{elapsed:?}");
}

#[test]
fn cli_usage_errors_have_a_json_envelope() {
    let e = Sandbox::new();
    let response = e.request(&["mouse", "unknown-action"]);
    assert_eq!(response["error"]["code"], "invalid_input");
    assert!(!e.root().join("daemon.id").exists());
}

#[test]
fn v2_lua_cli_and_schema_agree() {
    let e = Sandbox::new();
    let dry = e.run(&["run", "tests/lua/v2.lua", "--dry-run"]);
    assert_eq!(dry["result"]["calls"], 12);
    for trace in dry["trace"].as_array().unwrap() {
        for step in trace["steps"].as_array().unwrap() {
            compute_core::protocol::Command::parse(
                step["method"].as_str().unwrap(),
                &step["params"],
            )
            .unwrap();
        }
    }
    let wrong = e.request(&["mouse", "click", "--button", "unknown"]);
    assert_eq!(wrong["error"]["code"], "invalid_input");
    assert!(!e.root().join("daemon.id").is_file());
    let schema = e.run(&["schema"]);
    assert_eq!(schema["version"], 2);
    assert!(schema["schemas"]["keyboard.type"]["properties"]["text"].is_object());
    let result = e.run(&[
        "workflow",
        "run",
        "examples/hello.lua",
        "greet",
        "--name",
        "Ada",
    ]);
    assert_eq!(result["result"]["greeting"], "Hello, Ada!");
}
#[test]
fn abandoned_operation_reaches_a_terminal_state() {
    let e = Sandbox::new();
    let id = uuid::Uuid::new_v4().to_string();
    let dir = e.root().join("operations").join(&id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("operation.json"),
        json!({"id":id,"status":"running","started":0}).to_string(),
    )
    .unwrap();
    assert_eq!(e.run(&["operation", "get", &id])["status"], "failed");
    assert_eq!(
        e.request(&["operation", "result", &id])["error"]["code"],
        "supervisor_lost"
    );
}

#[test]
fn upgrade_requires_explicit_setup() {
    let e = Sandbox::new();
    let cfg = e.root().join("config.toml");
    std::fs::write(
        &cfg,
        "theme='dark'\n[apps]\ndesktop='builtin:desktop'\nhello='examples/hello.lua'",
    )
    .unwrap();
    let s = e.run(&["config", "show"]);
    assert_eq!(s["access"], "unconfigured");
    assert_eq!(s["theme"], "dark");
    assert_eq!(s["apps"]["hello"], "examples/hello.lua");
    assert_eq!(s["apps"].get("desktop"), None);
    for args in [
        &["server", "start"][..],
        &["screen", "capture"],
        &["run", "tests/lua/ping.lua"],
        &["workflow", "schema", "hello"],
    ] {
        assert_eq!(
            e.request(args)["error"]["code"],
            "permission_denied",
            "{args:?}"
        )
    }
    assert!(!e.root().join("daemon.id").exists());
    assert_eq!(e.run(&["server", "status"])["status"], "stopped");
}
#[test]
fn limited_access_rejects_unscoped_commands_and_history() {
    let e = Sandbox::new();
    let first = e.run(&[
        "workflow",
        "run",
        "examples/hello.lua",
        "greet",
        "--async",
        "--name",
        "Ada",
    ]);
    let id = first["id"].as_str().unwrap();
    e.wait(id, |s| s["status"] == "completed");
    std::fs::write(e.root().join("config.toml"), "access='limited'").unwrap();
    for args in [
        &["screen", "capture"][..],
        &["screen", "snapshot"],
        &["clipboard", "read"],
        &["session", "events"],
        &["operation", "result", id],
        &["observe", "frames"],
        &["model", "chat"],
        &["browser", "inspect", "--script", "document.title"],
        &["exec", "--", "unused"],
    ] {
        let response = e.request(args);
        assert_eq!(
            response["error"]["code"], "permission_denied",
            "{args:?} {response}"
        );
    }
    let desktop = e.run(&["workflow", "schema", "desktop"]);
    assert!(desktop["commands"]["wait_stable"].is_null());
    assert!(desktop["commands"]["observe"].is_object());
    let out = e
        .cmd()
        .args([
            "call",
            "batch",
            "--params",
            r#"{"steps":[{"method":"screen.capture"},{"method":"ping"}]}"#,
        ])
        .output()
        .unwrap();
    let batch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        batch["data"]["results"][0]["error"]["code"],
        "permission_denied"
    );
    assert_eq!(batch["data"]["executed"], 1);
}
#[test]
fn restricted_lua_and_local_modules() {
    let e = Sandbox::new();
    std::fs::write(e.root().join("config.toml"), "access='limited'").unwrap();
    let manifest = e.root().join("app.toml");
    std::fs::write(&manifest, "id='sample'\ntitle='Sample'\nkind='lua'").unwrap();
    std::fs::create_dir(e.root().join("modules")).unwrap();
    std::fs::write(
        e.root().join("modules/math_helper.lua"),
        "return function(i) return i*2 end",
    )
    .unwrap();
    std::fs::write(e.root().join("main.lua"),r#"
        assert(not io and not os and not package and not debug and not load and not loadfile and not dofile)
        assert(not __context and not __compute_batch and not __compute_write_json and not _G)
        assert(not pcall(require,"socket") and not pcall(require,"../other"))
        local c = require("compute")
        local twice = require("math_helper")
        return c.app{name="sample",commands={
            echo={input={n=c.integer()},run=function(ctx,v)
                assert(not ctx.artifact and not ctx.state)
                return {n=twice(v.n)}
            end},
            forbidden={run=function() return c.request("clipboard.read") end}
        }}
    "#).unwrap();
    e.run(&["apps", "install", manifest.to_str().unwrap()]);
    assert!(e.run(&["workflow", "schema", "sample"])["commands"]["echo"].is_object());
    let r = e.run(&["workflow", "run", "sample", "echo", "--n", "21"]);
    assert_eq!(r["result"]["n"], 42);
    assert_eq!(
        e.request(&["workflow", "run", "sample", "forbidden"])["error"]["code"],
        "permission_denied"
    );
}
#[test]
fn policy_change_invalidates_pending_approval() {
    let e = Sandbox::new();
    let r = e.run(&[
        "workflow",
        "run",
        "tests/lua/app-approval.lua",
        "needs-approval",
        "--async",
        "--message",
        "test",
    ]);
    let id = r["id"].as_str().unwrap();
    let state = e.wait(id, |s| s["approval"]["status"] == "pending");
    let key = state["approval"]["id"].as_str().unwrap();
    compute_core::atomic(&e.root().join("config.toml"), b"access='limited'").unwrap();
    assert_eq!(
        e.request(&["operation", "approve", id, "--approval-id", key])["error"]["code"],
        "permission_denied"
    );
    let result = e.root().join("operations").join(id).join("result.json");
    let t = Instant::now();
    while !result.exists() {
        assert!(t.elapsed() < Duration::from_secs(5));
        sleep(Duration::from_millis(30))
    }
    assert_eq!(
        compute_core::read_json(&result).unwrap()["error"]["code"],
        "permission_denied"
    );
}
#[test]
fn catalog_and_browser_capabilities_are_detected_without_launching() {
    let e = Sandbox::new();
    let exe = env!("CARGO_BIN_EXE_compute");
    std::fs::write(e.root().join("config.toml"), format!("access='full'\ndisabled_apps=['steam']\n[executables]\nchrome='{exe}'\nzen='{exe}'\nsteam='{exe}'\ndiscord='{exe}'")).unwrap();
    let list = e.run(&["apps", "refresh"]);
    assert_eq!(list["steam"]["available"], false);
    for name in ["chrome", "zen", "discord"] {
        let schema = e.run(&["workflow", "schema", name]);
        let commands = &schema["commands"];
        assert!(commands["launch"].is_object());
        assert_eq!(
            commands["list_tabs"].is_object(),
            matches!(name, "chrome" | "zen")
        );
        assert_eq!(commands["open_channel"].is_object(), name == "discord");
    }
    let dry = e.run(&["workflow", "run", "zen", "new_tab", "--dry-run"]);
    assert_eq!(dry["result"]["params"]["action"], "new_tab");
    assert!(!e.root().join("daemon.id").is_file());
}

#[test]
fn amazon_is_a_builtin_website_with_permission_scoped_commands() {
    let e = Sandbox::new();
    let cfg = e.root().join("config.toml");
    let exe = env!("CARGO_BIN_EXE_compute");
    let setup = |grants: &str| {
        std::fs::write(
            &cfg,
            format!("browser='zen'\n{grants}\n[executables]\nzen='{exe}'"),
        )
        .unwrap();
    };
    setup("access='limited'\nallowed_sites=['amazon.com']");
    let app = e.run(&["apps", "info", "amazon"]);
    assert_eq!(app["kind"], "website");
    assert_eq!(app["installed"], true);
    assert_eq!(app["available"], false);
    assert_eq!(app["hosts"], json!(["www.amazon.com"]));
    setup("access='limited'\nallowed_sites=['www.amazon.com']");
    let schema = e.run(&["workflow", "schema", "amazon"]);
    assert_eq!(schema["commands"].as_object().unwrap().len(), 4);
    assert!(schema["commands"]["add_to_cart"].is_null());
    assert_eq!(
        schema["commands"]["get_reviews"]["input"]["properties"]["limit"]["default"],
        10
    );
    let zen = e.run(&["apps", "info", "zen"]);
    setup(&format!(
        "access='limited'\nallowed_sites=['www.amazon.com']\nallowed_apps=['{}']",
        zen["executable"].as_str().unwrap()
    ));
    let schema = e.run(&["workflow", "schema", "amazon"]);
    assert!(schema["commands"]["add_to_cart"].is_object());
    for command in [
        "search",
        "get_reviews",
        "get_product",
        "view_cart",
        "add_to_cart",
    ] {
        let mut args = vec!["workflow", "run", "amazon", command, "--dry-run"];
        match command {
            "search" => args.extend(["--query", "coffee dripper"]),
            "view_cart" => (),
            "add_to_cart" => args.extend(["--product", "1234567890", "--quantity", "2"]),
            _ => args.extend(["--product", "B000000001"]),
        }
        let response = e.request(&args);
        assert_eq!(
            response["error"]["code"], "dry_run",
            "{command}: {response}"
        );
    }
    assert_eq!(
        e.request(&[
            "workflow",
            "run",
            "amazon",
            "add_to_cart",
            "--dry-run",
            "--product",
            "B000000001",
            "--quantity",
            "0"
        ])["error"]["code"],
        "invalid_input"
    );
    setup("access='full'\ndisabled_apps=['zen']");
    assert_eq!(e.run(&["apps", "info", "amazon"])["available"], false);
    setup("access='full'\ndisabled_apps=['amazon']");
    assert_eq!(e.run(&["apps", "info", "amazon"])["available"], false);
    let manifest = e.root().join("app.toml");
    std::fs::write(&manifest, "id='amazon'\ntitle='Legacy'\nkind='lua'").unwrap();
    std::fs::write(e.root().join("main.lua"), "error('no discovery execution')").unwrap();
    setup(&format!(
        "access='full'\n[apps]\namazon='{}'",
        manifest.display()
    ));
    let apps = e.run(&["apps", "list"]);
    assert_eq!(apps["local_amazon"]["title"], "Legacy");
    assert_eq!(apps["amazon"]["available"], true);
    assert!(!e.root().join("daemon.id").exists());
}
#[test]
fn site_package_requires_browser_and_exact_domain_but_no_browser_grant() {
    let e = Sandbox::new();
    let manifest = e.root().join("app.toml");
    let cfg = e.root().join("config.toml");
    let exe = env!("CARGO_BIN_EXE_compute");
    std::fs::write(
        &manifest,
        "id='demo'\ntitle='Site demo'\nkind='website'\nhosts=['example.org']\n",
    )
    .unwrap();
    std::fs::write(
        e.root().join("main.lua"),
        "error('discovery must never run this file')",
    )
    .unwrap();
    let configure = |host: &str| {
        std::fs::write(&cfg,format!("access='limited'\nallowed_sites=['{host}']\n[executables]\nchrome='{exe}'\n[apps]\ndemo='{}'",manifest.display())).unwrap()
    };
    configure("other.example.org");
    assert_eq!(e.run(&["apps", "info", "demo"])["available"], false);
    assert_eq!(
        e.request(&["browser", "open", "--url", "https://example.org/"])["error"]["code"],
        "permission_denied"
    );
    configure("example.org");
    let list = e.run(&["apps", "list"]);
    assert_eq!(list["demo"]["available"], true);
    assert_eq!(list["chrome"]["available"], false);
    assert!(e.run(&["workflow", "schema", "desktop"])["commands"]["open_website"].is_object());
    assert_eq!(
        e.request(&[
            "browser",
            "open",
            "--url",
            "https://example.org.evil.invalid/"
        ])["error"]["code"],
        "permission_denied"
    );
}
#[test]
fn restricted_schema_cannot_use_host_io() {
    let e = Sandbox::new();
    std::fs::write(e.root().join("config.toml"), "access='limited'").unwrap();
    let path = e.root().join("access.lua");
    std::fs::write(&path, "return io.open('unavailable', 'r')").unwrap();
    let response = e.request(&["workflow", "schema", path.to_str().unwrap()]);
    assert_eq!(response["ok"], false);
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("io")
    );
    assert!(!e.root().join("daemon.id").exists());
}
