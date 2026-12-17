use super::*;
use compute_core::service as shared;
use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct Service(Mutex<()>);

fn status() -> Result<&'static str> {
    Ok(match shared::status(&home()?)?["status"].as_str() {
        Some("running") => "running",
        Some("starting") => "starting",
        _ => "stopped",
    })
}
impl Service {
    pub(super) fn monitor(app: AppHandle) {
        std::thread::spawn(move || {
            let Ok(root) = home() else { return };
            let config = root.join("config.toml");
            let mut modified = None;
            let mut last = Value::Null;
            loop {
                let now = shared::status(&root).unwrap_or_else(|_| json!({"status":"failed"}));
                if now != last {
                    let _ = app.emit("server-status", &now["status"]);
                    last = now;
                }
                let stamp = config.metadata().and_then(|m| m.modified()).ok();
                if stamp != modified {
                    modified = stamp;
                    let _ = app.emit("settings-changed", ());
                }
                std::thread::sleep(Duration::from_millis(650));
            }
        });
    }
    pub(super) fn command(&self, app: &AppHandle, action: &str) -> Result<&'static str> {
        if action == "status" {
            return status();
        }
        let _guard = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Service unavailable"))?;
        let root = home()?;
        if matches!(action, "stop" | "restart") {
            let _ = app.emit("server-status", "stopping");
            shared::stop(&root)?;
            let _ = app.emit("server-status", "stopped");
        }
        if matches!(action, "start" | "restart") && status()? == "stopped" {
            Settings::load()?.configured()?;
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(root.join("server.log"))?;
            let mut cmd = Command::new(cli()?);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let mut child = cmd
                .args(["server", "start"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(log)
                .spawn()?;
            let _ = app.emit("server-status", "starting");
            let start = Instant::now();
            loop {
                if let Some(exit) = child.try_wait()? {
                    let _ = app.emit("server-status", "failed");
                    anyhow::bail!("Server exited during startup ({exit}). Check the server log.")
                }
                if status()? == "running" {
                    break;
                }
                if start.elapsed() > Duration::from_secs(45) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = app.emit("server-status", "failed");
                    anyhow::bail!("Server did not become ready. Check the server log.")
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        let state = status()?;
        let _ = app.emit("server-status", state);
        Ok(state)
    }
}
