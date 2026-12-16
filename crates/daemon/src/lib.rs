use anyhow::{Context, Result, ensure};
use compute_core::*;
use compute_engine::Engine;
use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const LIMIT: u64 = 32 * 1024 * 1024;
fn endpoint(root: &Path) -> Result<Name<'static>> {
    #[cfg(windows)]
    {
        let key = fs::read_to_string(root.join("daemon.id"))?;
        Ok(format!("compute-{}", uuid::Uuid::parse_str(&key)?)
            .to_ns_name::<interprocess::local_socket::GenericNamespaced>()?)
    }
    #[cfg(unix)]
    {
        let path = root.join("daemon.sock");
        let socket = if path.as_os_str().len() > 100 {
            std::path::PathBuf::from(fs::read_to_string(root.join("daemon.id"))?)
        } else {
            path
        };
        Ok(socket.to_fs_name::<interprocess::local_socket::GenericFilePath>()?)
    }
}
fn line(stream: &mut Stream) -> Result<String> {
    let mut s = String::new();
    BufReader::new(stream.take(LIMIT)).read_line(&mut s)?;
    ensure!(s.ends_with('\n'), "missing or oversized IPC response");
    Ok(s)
}
pub fn serve() -> Result<()> {
    let root = home()?;
    let lock = fs::File::create(root.join("daemon.lock"))?;
    lock.try_lock().context("daemon already active")?;
    #[cfg(windows)]
    atomic(
        &root.join("daemon.id"),
        uuid::Uuid::new_v4().to_string().as_bytes(),
    )?;
    #[cfg(unix)]
    let _short_path = {
        let p = root.join("daemon.sock");
        if p.as_os_str().len() > 100 {
            use std::os::unix::fs::PermissionsExt;
            let tmp = tempfile::Builder::new()
                .prefix("compute-")
                .permissions(fs::Permissions::from_mode(0o700))
                .tempdir_in("/tmp")?;
            atomic(
                &root.join("daemon.id"),
                tmp.path().join("ipc").as_os_str().as_encoded_bytes(),
            )?;
            Some(tmp)
        } else {
            if p.try_exists()? {
                fs::remove_file(p)?
            }
            None
        }
    };
    let listener = ListenerOptions::new()
        .name(endpoint(&root)?)
        .create_sync()?;
    let mut engine = Engine::new(root)?;
    for client in listener.incoming() {
        let mut c = client?;
        #[cfg(unix)]
        c.set_recv_timeout(Some(Duration::from_secs(5)))?;
        let mut stop = false;
        let res = match line(&mut c).and_then(|s| Ok(serde_json::from_str::<Request>(&s)?)) {
            Ok(req) => {
                let res = engine.handle(&req);
                stop = req.method == "shutdown" && res["ok"] == true;
                res
            }
            Err(e) => error("invalid_request", e),
        };
        let _ = writeln!(c, "{res}");
        if stop {
            break;
        }
    }
    Ok(())
}
pub fn send(r: &Request) -> Result<Value> {
    let mut c = Stream::connect(endpoint(&home()?)?)?;
    #[cfg(unix)]
    c.set_recv_timeout(Some(Duration::from_secs(3660)))?;
    writeln!(c, "{}", serde_json::to_string(r)?)?;
    Ok(serde_json::from_str(&line(&mut c)?)?)
}
pub fn ping() -> Result<Value> {
    data(send(&Request::new(
        "default",
        "ping",
        serde_json::json!({}),
        None,
    ))?)
}
pub fn ensure_started(exe: &Path) -> Result<Value> {
    if let Ok(r) = ping() {
        return Ok(r);
    }
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args(["daemon", "run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Ok(r) = ping() {
            return Ok(r);
        }
        ensure!(start.elapsed().as_secs() < 10, "daemon failed to start");
        if child.try_wait()?.is_some() && start.elapsed().as_secs() > 1 {
            anyhow::bail!("daemon exited during startup")
        }
        sleep(Duration::from_millis(50));
    }
}
pub fn acquire(session: &str, owner: &str, wait: u64) -> Result<String> {
    acquire_until(session, owner, wait, || false)?.context("acquisition cancelled")
}

/// Poll outside the daemon so a pending request cannot prevent the owner from releasing.
pub fn acquire_until(
    session: &str,
    owner: &str,
    wait: u64,
    cancelled: impl Fn() -> bool,
) -> Result<Option<String>> {
    let start = Instant::now();
    loop {
        if cancelled() {
            return Ok(None);
        }
        let r = send(&Request::new(
            session,
            "control_session_acquire",
            serde_json::json!({"owner":owner,"ttlMs":600000}),
            None,
        ))?;
        if r["code"] != "desktop_busy" || start.elapsed().as_millis() >= u128::from(wait) {
            return Ok(Some(field(&data(r)?["session"], "token")?.to_owned()));
        }
        sleep(Duration::from_millis(100));
    }
}
pub fn release(session: &str, key: &str) -> Result<Value> {
    data(send(&Request::new(
        session,
        "control_session_release",
        serde_json::json!({}),
        Some(key.to_owned()),
    ))?)
}
