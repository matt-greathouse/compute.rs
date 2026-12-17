use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Service(Mutex<Process>);

struct Process {
    child: Option<Child>,
    status: &'static str,
}
impl Default for Process {
    fn default() -> Self {
        Self {
            child: None,
            status: "stopped",
        }
    }
}
impl Process {
    fn set(&mut self, app: &AppHandle, status: &'static str) {
        self.status = status;
        let _ = app.emit("server-status", status);
    }

    fn start(&mut self, app: &AppHandle) -> Result<()> {
        self.set(app, "starting");
        let dir = tempfile::tempdir_in(home()?)?;
        let ready = dir.path().join("ready");
        let log = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(home()?.join("server.log"))?;
        let mut cmd = Command::new(cli()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .args(["server", "start"])
            .env("COMPUTE_READY_FILE", &ready)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()?;
        let start = Instant::now();
        loop {
            if let Some(exit) = child.try_wait()? {
                anyhow::bail!("Server exited during startup ({exit}). Check the server log.")
            }
            if ready.is_file() {
                break;
            }
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("Server did not become ready. Check the server log.")
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let pid = child.id();
        self.child = Some(child);
        self.set(app, "running");
        let app = app.clone();
        // Only monitor the process owned by this launch, including tray starts.
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let service = app.state::<Service>();
                let Ok(mut process) = service.0.lock() else {
                    break;
                };
                let Some(c) = process.child.as_mut().filter(|c| c.id() == pid) else {
                    break;
                };
                if !matches!(c.try_wait(), Ok(None)) {
                    process.child = None;
                    process.set(&app, "failed");
                    let _ = app.emit("notice", "Server exited. Check the server log.");
                    break;
                }
            }
        });
        Ok(())
    }
}

impl Service {
    pub(super) fn command(&self, app: &AppHandle, action: &str) -> Result<&'static str> {
        let mut p = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("server state unavailable"))?;
        if matches!(action, "stop" | "restart") {
            p.set(app, "stopping");
            if let Some(child) = p.child.as_mut() {
                if child.try_wait()?.is_none() {
                    child.kill()?;
                }
                child.wait()?;
            }
            p.child = None;
            p.set(app, "stopped");
        }
        if matches!(action, "start" | "restart")
            && p.child.is_none()
            && let Err(e) = p.start(app)
        {
            p.set(app, "failed");
            return Err(e);
        }
        Ok(p.status)
    }
}
