use super::*;
impl Job {
    pub fn run(mut self, background: bool) -> Result<Value> {
        let cfg = Settings::load()?;
        cfg.check_policy(self.policy.as_deref())?;
        self.policy = Some(cfg.policy_id());
        if self.agent_stdio {
            cfg.require_full()?;
        }
        if let Some(id) = self.script.strip_prefix("builtin:") {
            permit(
                compute_platform::catalog::reserved(id)
                    && compute_platform::catalog::built_in(&cfg, id).available,
                "Integration unavailable or disabled.",
            )?;
        }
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
        let state = json!({"id":id,"status":"running","background":background,"policy":self.policy,"started":now(),"command":self.command,"script":self.script,"session":self.session});
        write_json(&path.join("operation.json"), &state)?;
        if background {
            if let Err(e) = self.spawn_supervisor(id, &path) {
                return terminal(&path, error("supervisor_failed", format!("{e:#}")));
            }
            Ok(ok(json!({"id":id,"status":"running"})))
        } else {
            self.finish(id)
        }
    }
    fn spawn_supervisor(&self, id: Uuid, path: &Path) -> Result<()> {
        let mut child = hidden_command()?
            .args(["supervise", &id.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut send = || -> Result<()> {
            child
                .stdin
                .take()
                .context("supervisor stdin missing")?
                .write_all(&serde_json::to_vec(self)?)?;
            let start = Instant::now();
            while !path.join("ready").is_file() {
                ensure!(
                    child.try_wait()?.is_none(),
                    "supervisor exited before startup"
                );
                ensure!(
                    start.elapsed() < Duration::from_secs(10),
                    "supervisor startup timed out"
                );
                sleep(Duration::from_millis(10));
            }
            Ok(())
        };
        if let Err(err) = send() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    pub fn finish(self, id: Uuid) -> Result<Value> {
        let path = operation_dir(id)?;
        let lock = fs::File::create(path.join("supervisor.lock"))?;
        lock.try_lock()?;
        atomic(&path.join("ready"), b"1")?;
        let _span = tracing::info_span!("operation",%id,session=%self.session).entered();
        let result = self
            .execute(Some(&path))
            .unwrap_or_else(|e| error("worker_failed", format!("{e:#}")));
        let mut result = result;
        if let Some(data) = result["data"].as_object_mut() {
            data.insert("operation_id".into(), json!(id));
            if let Some(Value::Array(trace)) = data.remove("trace") {
                let mut lines = String::new();
                for row in trace {
                    lines.push_str(&row.to_string());
                    lines.push('\n')
                }
                atomic(&path.join("trace.jsonl"), lines.as_bytes())?;
            }
        }
        terminal(&path, result)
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
        let settings = Settings::at(&root)?;
        settings.check_policy(self.policy.as_deref())?;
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
            vars["__ac_app_input"] = self.input.clone();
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
        let deadline = now()
            + i64::try_from(
                Duration::from_secs(self.timeout)
                    .saturating_sub(start.elapsed())
                    .as_millis(),
            )?;
        let ctx = json!({"session":self.session,"control_session":token,"managed_lease":managed,"control_scope":"desktop:local","active_control_opts":{"owner":owner,"ttl_ms":600000},"vars":vars,"monotonic_ms":0,"dry_run":self.dry_run,"agent_stdio":self.agent_stdio});
        write_json(
            &work.join("job.json"),
            &json!({"policy":self.policy,"context":ctx,"deadline_ms":deadline,"operation_id":op.and_then(Path::file_name).and_then(|s|s.to_str()),"args":self.args,"path":self.script,"schema":self.schema}),
        )?;
        if interrupted() {
            return Ok(stopped());
        }
        Settings::load()?.check_policy(self.policy.as_deref())?;
        let recording = if settings.full()
            && settings.recording
            && !self.dry_run
            && !self.schema
            && self.command.is_some()
        {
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
            if Settings::load()
                .and_then(|s| s.check_policy(self.policy.as_deref()))
                .is_err()
            {
                let _ = c.kill();
                let _ = c.wait();
                break error(
                    "permission_denied",
                    "Access changed while the workflow was running",
                );
            }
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
                if let Err(e) = renew(&key_file, &self.session) {
                    let _ = c.kill();
                    let _ = c.wait();
                    break error("lease_lost", format!("desktop lease renewal failed: {e:#}"));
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
            && !key.is_empty()
        {
            let _ = daemon::release(&self.session, &key);
        }
    }
}

fn renew(key: &Path, session: &str) -> Result<()> {
    let change = fs::File::create(key.with_extension("lock"))?;
    match change.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let token = fs::read_to_string(key)?;
    // An empty key records an intentional release while awaiting approval.
    if !token.is_empty() {
        data(daemon::send(&Request::new(
            session,
            "session.renew",
            json!({}),
            Some(token),
        ))?)?;
    }
    Ok(())
}
#[test]
fn distinguishes_missing_and_released_lease() {
    let d = tempfile::tempdir().unwrap();
    let k = d.path().join("lease");
    assert!(renew(&k, "test").is_err());
    atomic(&k, b"").unwrap();
    assert!(renew(&k, "test").is_ok());
}
