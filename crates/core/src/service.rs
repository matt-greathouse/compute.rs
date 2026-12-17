//! Shared server lifecycle. The OS releases the profile lock on process exit.
use super::*;
use std::{
    fs::File,
    thread::sleep,
    time::{Duration, Instant},
};

fn lock(root: &Path) -> Result<File> {
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("server.lock"))?)
}
pub struct Owner {
    _guard: File,
    root: PathBuf,
    id: uuid::Uuid,
}
impl Owner {
    pub fn acquire(root: &Path) -> Result<Self> {
        let guard = lock(root)?;
        guard
            .try_lock()
            .context("Compute server already running for this profile")?;
        let owner = Self {
            _guard: guard,
            root: root.into(),
            id: uuid::Uuid::new_v4(),
        };
        owner.publish("starting", "", "none")?;
        Ok(owner)
    }
    pub fn publish(&self, status: &str, listen: &str, auth: &str) -> Result<()> {
        write_json(
            &self.root.join("server.json"),
            &json!({"id":self.id,"status":status,"listen":listen,"auth":auth,"pid":std::process::id()}),
        )
    }
    pub fn stopping(&self) -> bool {
        self.root.join(format!("stop-{}", self.id)).exists()
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.root.join("server.json"));
        let _ = fs::remove_file(self.root.join(format!("stop-{}", self.id)));
    }
}
pub fn status(root: &Path) -> Result<Value> {
    let file = lock(root)?;
    match file.try_lock() {
        Ok(()) => Ok(json!({"status":"stopped"})),
        Err(fs::TryLockError::WouldBlock) => {
            Ok(read_json(&root.join("server.json"))
                .unwrap_or_else(|_| json!({"status":"starting"})))
        }
        Err(e) => Err(e.into()),
    }
}
pub fn stop(root: &Path) -> Result<Value> {
    let start = Instant::now();
    let mut requested = None;
    loop {
        let state = status(root)?;
        if state["status"] == "stopped" {
            return Ok(state);
        }
        if let Some(id) = state["id"].as_str() {
            let id = uuid::Uuid::parse_str(id)?;
            if requested.is_some_and(|old| old != id) {
                return Ok(state);
            }
            if requested.is_none() {
                atomic(&root.join(format!("stop-{id}")), b"")?;
                requested = Some(id);
            }
        }
        ensure!(
            start.elapsed() < Duration::from_secs(30),
            "Server still stopping"
        );
        sleep(Duration::from_millis(50));
    }
}
pub fn refresh(root: &Path) -> Result<()> {
    atomic(
        &root.join("catalog.revision"),
        uuid::Uuid::new_v4().as_bytes(),
    )
}
