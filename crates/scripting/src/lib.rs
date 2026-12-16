use anyhow::{Context, Result, bail, ensure};
use compute_core::*;
use compute_daemon as daemon;
use compute_platform::recording::Recording;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use uuid::Uuid;
const DESKTOP: &str = include_str!("../../../resources/apps/desktop.lua");
const RUNTIME: &str = include_str!("compute.lua");
fn yes() -> u64 {
    600
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Job {
    pub script: String,
    pub session: String,
    pub command: Option<String>,
    pub schema: bool,
    pub dry_run: bool,
    pub agent_stdio: bool,
    pub args: Vec<String>,
    pub input: Value,
    pub vars: Value,
    pub token: Option<String>,
    #[serde(default = "yes")]
    pub timeout: u64,
}
impl Job {
    pub fn new(path: &str) -> Self {
        Self {
            script: path.into(),
            session: "default".into(),
            command: None,
            schema: false,
            dry_run: false,
            agent_stdio: false,
            args: vec![],
            input: json!({}),
            vars: json!({}),
            token: None,
            timeout: 600,
        }
    }
    pub fn configured(name: &str) -> Result<Self> {
        let settings = Settings::load()?;
        Ok(Self::new(
            settings.apps.get(name).context("unregistered app")?,
        ))
    }
    pub fn run(self, background: bool) -> Result<Value> {
        ensure!(
            self.input.is_object() && self.vars.is_object(),
            "expected object input and vars"
        );
        ensure!((1..=14400).contains(&self.timeout), "invalid timeout");
        if self.schema || self.command.is_none() && !background {
            return self.execute(None);
        }
        let id = Uuid::new_v4();
        let path = operation_dir(id)?;
        private_dir(&path)?;
        let state = json!({"id":id,"status":"running","background":background,"started":now(),"command":self.command,"script":self.script,"session":self.session});
        write_json(&path.join("operation.json"), &state)?;
        if background {
            let mut cmd = hidden_command()?;
            cmd.args(["supervise", &id.to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let mut c = cmd.spawn()?;
            c.stdin
                .take()
                .context("supervisor stdin missing")?
                .write_all(&serde_json::to_vec(&self)?)?;
            Ok(ok(json!({"id":id,"status":"running"})))
        } else {
            self.finish(id)
        }
    }
    pub fn finish(self, id: Uuid) -> Result<Value> {
        let path = operation_dir(id)?;
        let result = self
            .execute(Some(&path))
            .unwrap_or_else(|e| error("worker_failed", format!("{e:#}")));
        let mut result = result;
        if let Some(data) = result["data"].as_object_mut() {
            data.insert("operationId".into(), json!(id));
            if let Some(Value::Array(trace)) = data.remove("trace") {
                let mut lines = String::new();
                for row in trace {
                    lines.push_str(&row.to_string());
                    lines.push('\n')
                }
                atomic(&path.join("trace.jsonl"), lines.as_bytes())?;
            }
        }
        write_json(&path.join("result.json"), &result)?;
        let mut state = read_json(&path.join("operation.json"))?;
        state["finished"] = json!(now());
        state["status"] = json!(if result["ok"] == true {
            "completed"
        } else if result["code"] == "operation_cancelled" {
            "cancelled"
        } else {
            "failed"
        });
        write_json(&path.join("operation.json"), &state)?;
        Ok(result)
    }
    fn execute(&self, op: Option<&Path>) -> Result<Value> {
        let start = Instant::now();
        let cancelled = || op.is_some_and(|p| p.join("cancel").exists());
        let interrupted = || cancelled() || start.elapsed().as_secs() >= self.timeout;
        let stopped = || {
            if cancelled() {
                error("operation_cancelled", "operation cancelled")
            } else {
                error("timeout", "worker timed out")
            }
        };
        let root = home()?;
        let temp = tempfile::Builder::new()
            .prefix("worker-")
            .tempdir_in(&root)?;
        let work = temp.path();
        let key_file = work.join("lease");
        let mut vars = self.vars.clone();
        ensure!(
            !vars
                .as_object()
                .context("invalid variables")?
                .keys()
                .any(|s| s.starts_with("__ac_")),
            "reserved variable"
        );
        if self.schema {
            vars["__ac_app_mode"] = json!("schema")
        } else if let Some(name) = &self.command {
            vars["__ac_app_mode"] = json!("run");
            vars["__ac_app_command"] = json!(name);
            vars["__ac_app_input_json"] = json!(self.input.to_string());
        }
        let artifacts = op.unwrap_or(&root).join("artifacts");
        private_dir(&artifacts)?;
        vars["__ac_artifacts_dir"] = json!(artifacts);
        if let Some(dir) = op {
            vars["__ac_operation_dir"] = json!(dir)
        }
        let mut token = self.token.clone();
        let owner = format!("worker-{}", Uuid::new_v4());
        let managed = token.is_none() && !self.dry_run && !self.schema;
        let _guard = Lease {
            session: self.session.clone(),
            key: key_file.clone(),
            owned: managed,
        };
        if !self.schema && !self.dry_run {
            daemon::ensure_started(&std::env::current_exe()?)?;
            if managed {
                let Some(t) = daemon::acquire_until(&self.session, &owner, 30000, interrupted)?
                else {
                    return Ok(stopped());
                };
                if let Err(e) = atomic(&key_file, t.as_bytes()) {
                    let _ = daemon::release(&self.session, &t);
                    return Err(e);
                }
                token = Some(t);
            }
        }
        let ctx = json!({"session":self.session,"control_session":token,"managed_lease":managed,"control_scope":"desktop:local","active_control_opts":{"owner":owner,"ttlMs":600000},"vars":vars,"monotonic_ms":0,"dry_run":self.dry_run,"agent_stdio":self.agent_stdio});
        write_json(
            &work.join("job.json"),
            &json!({"context":ctx,"args":self.args,"path":self.script,"schema":self.schema}),
        )?;
        if interrupted() {
            return Ok(stopped());
        }
        let settings = Settings::load()?;
        let recording =
            if settings.recording && !self.dry_run && !self.schema && self.command.is_some() {
                Some(Recording::start(settings.retention_days))
            } else {
                None
            };
        let mut cmd = hidden_command()?;
        cmd.arg("worker").arg(work).env("COMPUTE_HOME", &root);
        if !self.agent_stdio {
            cmd.stdin(Stdio::null()).stdout(Stdio::null());
        }
        let mut c = cmd.spawn()?;
        let mut last = Instant::now();
        let mut result = loop {
            if let Some(status) = c.try_wait()? {
                break if status.success() {
                    read_json(&work.join("reply.json"))?
                } else {
                    error("worker_failed", status)
                };
            }
            if interrupted() {
                // Let cooperative workers observe cancellation and run cleanup callbacks.
                if cancelled() {
                    let grace = Instant::now();
                    while grace.elapsed() < Duration::from_millis(300) {
                        if c.try_wait()?.is_some() {
                            break;
                        }
                        sleep(Duration::from_millis(15));
                    }
                }
                let _ = c.kill();
                let _ = c.wait();
                break stopped();
            }
            if managed && last.elapsed().as_secs() >= 20 {
                if let Ok(t) = fs::read_to_string(&key_file) {
                    let _ = daemon::send(&Request::new(
                        &self.session,
                        "control_session_renew",
                        json!({}),
                        Some(t),
                    ));
                }
                last = Instant::now();
            }
            sleep(Duration::from_millis(40));
        };
        if let Some(rec) = recording {
            result["recording"] = match rec.and_then(Recording::finish) {
                Ok(path) => json!({"path":path}),
                Err(e) => json!({"error":e.to_string()}),
            };
        }
        Ok(result)
    }
}
fn hidden_command() -> Result<Command> {
    #[allow(unused_mut)]
    let mut cmd = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}
struct Lease {
    session: String,
    key: PathBuf,
    owned: bool,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if self.owned
            && let Ok(key) = fs::read_to_string(&self.key)
        {
            let _ = daemon::release(&self.session, &key);
        }
    }
}
pub fn worker(work: &Path) -> Result<()> {
    let run = || -> Result<Value> {
        let job = read_json(&work.join("job.json"))?;
        let path = field(&job, "path")?;
        let text = if path == "builtin:desktop" {
            DESKTOP.into()
        } else {
            fs::read_to_string(path).with_context(|| format!("cannot read {path}"))?
        };
        let session = field(&job["context"], "session")?.to_owned();
        let key = work.join("lease");
        let schema = job["schema"] == true;
        let lua = mlua::Lua::new();
        let send = lua
            .create_function(move |_, (raw, t): (String, String)| {
                let request = || -> Result<String> {
                    ensure!(!schema, "actions are disabled during schema discovery");
                    let mut steps: Value = serde_json::from_str(&raw)?;
                    for step in steps.as_array_mut().context("expected array")? {
                        if step["params"] == json!([]) {
                            step["params"] = json!({})
                        }
                    }
                    let r = daemon::send(&Request::new(
                        &session,
                        "batch",
                        json!({"steps":steps}),
                        (!t.is_empty()).then_some(t),
                    ))?;
                    if let Some(rows) = r["data"]["results"].as_array() {
                        for row in rows {
                            if let Some(token) = row["data"]["session"]["token"].as_str() {
                                atomic(&key, token.as_bytes())?
                            }
                        }
                    }
                    Ok(r.to_string())
                };
                request().map_err(mlua::Error::external)
            })
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let execute = || -> mlua::Result<String> {
            lua.globals().set("__compute_batch", send)?;
            lua.globals().set(
                "__compute_write_json",
                lua.create_function(|_, (path, contents): (String, String)| {
                    atomic(Path::new(&path), contents.as_bytes()).map_err(mlua::Error::external)
                })?,
            )?;
            lua.globals()
                .set("__ac_context_json", job["context"].to_string())?;
            let args: Vec<String> =
                serde_json::from_value(job["args"].clone()).map_err(mlua::Error::external)?;
            let arg = lua.create_sequence_from(args.clone())?;
            arg.set(0, path)?;
            lua.globals().set("arg", arg)?;
            let runner: mlua::Function = lua.load(RUNTIME).set_name("compute.lua").eval()?;
            let chunk = lua.load(&text).set_name(path).into_function()?;
            let mut params = mlua::MultiValue::new();
            params.push_back(mlua::Value::Function(chunk));
            for a in args {
                params.push_back(mlua::Value::String(lua.create_string(a)?))
            }
            runner.call(params)
        };
        Ok(serde_json::from_str(
            &execute().map_err(|e| anyhow::anyhow!("{e}"))?,
        )?)
    };
    let result = run().unwrap_or_else(|e| error("script_failed", format!("{e:#}")));
    write_json(&work.join("reply.json"), &result)
}
pub fn operation_dir(id: Uuid) -> Result<PathBuf> {
    Ok(home()?.join("operations").join(id.to_string()))
}
pub fn operation(id: Uuid, action: &str, opts: &Value) -> Result<Value> {
    let dir = operation_dir(id)?;
    let mut state = read_json(&dir.join("operation.json"))?;
    let pending = state["status"] == "running";
    match action {
        "get" => {
            state["cancelRequested"] = json!(dir.join("cancel").exists());
            for key in ["progress", "approval"] {
                if let Ok(v) = read_json(&dir.join(format!("{key}.json"))) {
                    state[key] = v
                }
            }
            Ok(ok(state))
        }
        "result" => {
            if pending {
                Ok(ok(state))
            } else {
                read_json(&dir.join("result.json"))
            }
        }
        "cancel" => {
            ensure!(pending, "operation already ended");
            atomic(&dir.join("cancel"), b"1")?;
            Ok(ok(json!({"cancel_requested":true})))
        }
        "approve" | "deny" => {
            let lock = fs::File::create(dir.join("approval.lock"))?;
            lock.lock()?;
            let path = dir.join("approval.json");
            let mut v = read_json(&path)?;
            ensure!(
                pending
                    && !dir.join("cancel").exists()
                    && v["id"] == field(opts, "approvalId")?
                    && v["status"] == "pending"
                    && v["expires_at"].as_i64().unwrap_or(0) > now() / 1000,
                "approval missing or expired"
            );
            v["status"] = json!(if action == "approve" {
                "approved"
            } else {
                "denied"
            });
            v["note"] = opts["note"].clone();
            v["responded_at"] = json!(now() / 1000);
            write_json(&path, &v)?;
            Ok(ok(v))
        }
        _ => bail!("unknown operation action"),
    }
}
