use anyhow::{Context, Result, bail, ensure};
use compute_core::*;
use compute_platform as native;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};
mod access;
mod bridge;
mod browser;
pub mod daemon;
pub mod registration;
mod scheduler;
mod targets;
use compute_core::protocol::{Command, METHODS};
pub struct Engine {
    root: PathBuf,
    db: Store,
    started: Instant,
}
impl Engine {
    pub fn new(root: PathBuf) -> Result<Self> {
        Ok(Self {
            db: Store::open(&root)?,
            root,
            started: Instant::now(),
        })
    }
    pub fn handle(&mut self, req: &Request) -> Value {
        if req.version != 2 || !valid_name(&req.session) || !req.params.is_object() {
            return error(
                "invalid_request",
                "expected protocol v2, valid session and object params",
            );
        }
        if let Err(e) = self.check_running(req) {
            return failure(e);
        }
        let _span =
            tracing::info_span!("dispatch",method=%req.method,session=%req.session,operation=?req.operation_id).entered();
        match self.dispatch(req) {
            Ok(d) => ok(d),
            Err(e) => failure(e),
        }
    }
    fn check_running(&self, r: &Request) -> Result<()> {
        if let Some(expected) = &r.policy
            && r.method != "session.release"
        {
            Settings::at(&self.root)?.check_policy(Some(expected))?;
        }
        if r.deadline_ms.is_some_and(|d| now() >= d) {
            bail!(ComputeError::Expired)
        }
        if r.operation_id.is_some_and(|id| {
            self.root
                .join("operations")
                .join(id.to_string())
                .join("cancel")
                .exists()
        }) {
            bail!(ComputeError::Cancelled)
        }
        Ok(())
    }
    fn dispatch(&mut self, r: &Request) -> Result<Value> {
        let s = &r.session;
        let m = r.method.as_str();
        let mut p = r.params.clone();
        let token = r.token.as_deref();
        let command = Command::parse(m, &p)?;
        match &command {
            Command::Ping(_) => {
                return Ok(
                    json!({"message":"pong","session":s,"version":env!("CARGO_PKG_VERSION"),"pid":std::process::id()}),
                );
            }
            Command::Schema(_) | Command::Capabilities(_) => {
                return Ok(
                    json!({"version":2,"methods":METHODS,"schemas":Command::schemas(),"platform":std::env::consts::OS,"permissions":native::permissions(false).ok(),"lease":"desktop:local","runtime":std::env::current_exe()?}),
                );
            }
            Command::DaemonStop(_) => return Ok(json!({"stopping":true})),
            Command::Batch(_) => return batch(r, self.started, |step| self.handle(&step)),
            Command::DesktopPermissions(args) if args.request != Some(true) => {
                return native::permissions(false);
            }
            Command::SessionEvents(args) => {
                Settings::at(&self.root)?.require_full()?;
                return self.db.events(s, i64::from(args.limit.unwrap_or(50)));
            }
            _ if m.starts_with("session.") => {
                return self.db.control(s, &m[8..], &p, token);
            }
            Command::DesktopWait(args)
                if args.delay_ms.is_some_and(|n| n <= 1000)
                    && args.frontmost.is_none()
                    && args.stable_screen_ms.is_none() =>
            {
                return wait(args, || self.check_running(r));
            }
            _ => self.db.authorize(s, token)?,
        }
        let cfg = Settings::at(&self.root)?;
        cfg.check_policy(r.policy.as_deref())?;
        if m == "integration.invoke" {
            return access::integration(&cfg, &p, &self.root);
        }
        if !cfg.full() {
            if let Command::DesktopWait(args) = &command
                && args.delay_ms.is_some()
            {
                return wait(args, || self.check_running(r));
            }
            return access::limited(&cfg, m, &p, &self.root);
        }
        let m = command.method();
        let dir = self.root.join("sessions").join(s);
        private_dir(&dir)?;
        let refs_path = dir.join("refs.json");
        let refs = || -> Result<Vec<Value>> {
            if !refs_path.exists() {
                return Ok(vec![]);
            }
            Ok(serde_json::from_slice(&std::fs::read(&refs_path)?)?)
        };
        if let Some(pid) = p.get("focus_pid") {
            ensure!(
                pid.as_u64().is_some_and(|n| n > 0) && native::active()?["pid"] == *pid,
                "focus guard failed"
            );
        }
        if let Some(expected) = p["focus"].as_str().or(p["focus_app"].as_str()) {
            ensure!(
                matches_app(&native::active()?, expected),
                "focus guard failed"
            )
        }
        let mut result = match &command {
            Command::ScreenSnapshot(_) => {
                let v = native::execute(m, &p)?;
                write_json(&refs_path, &v["refs"])?;
                v
            }
            Command::TargetGet(_) => {
                let id = field(&p, "target")?.trim_start_matches('@');
                let row = refs()?
                    .into_iter()
                    .find(|v| v["ref"] == id)
                    .context("unknown reference")?;
                match p["field"].as_str() {
                    None | Some("all") => row,
                    Some("text") => row["name"].clone(),
                    Some(k) => row[k].clone(),
                }
            }
            Command::TargetFind(_) => {
                json!({"candidates":targets::find(field(&p,"query")?,&refs()?)})
            }
            Command::TargetResolve(_) | Command::TargetExplain(_) => {
                targets::resolve(&p, &refs()?)?
            }
            Command::DesktopWait(args) => wait(args, || self.check_running(r))?,
            Command::ObserveEvents(_) | Command::ObserveFrames(_) => {
                let events = self.db.events(s, p["limit"].as_i64().unwrap_or(50))?;
                if m == "observe.frames" {
                    let frames = events["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|v| v["detail"].get("frame"))
                        .collect::<Vec<_>>();
                    json!({"frames":frames})
                } else {
                    events
                }
            }
            Command::ImageInfo(_) | Command::ImageSplit(_) => images(m, &p)?,
            Command::ModelChat(_) => compute_inference::chat(&Settings::at(&self.root)?, &p, None)?,
            Command::BrowserInspect(_) | Command::BrowserOpen(_) => {
                browser::run(m, &p, &self.root)?
            }
            _ => {
                if m == "mouse.drag" && (p["from"].is_string() || p["to"].is_string()) {
                    targets::resolve_drag(&mut p, &refs()?)?;
                }
                if matches!(m, "mouse.click" | "mouse.move")
                    || m == "mouse.scroll" && p["target"].is_string() && p["anchor"] != false
                    || p["at"].is_string() && p["anchor"] != false
                    || m == "keyboard.type" && p["target"].is_string()
                {
                    if let Some(at) = p.get("at").cloned() {
                        p["target"] = at;
                    }
                    let target = targets::resolve(&p, &refs()?)?;
                    if let Some(pid) = target["pid"].as_u64() {
                        ensure!(
                            native::active()?["pid"] == pid,
                            "target application lost focus"
                        );
                    }
                    for (axis, offset) in [("x", "at_offset_x"), ("y", "at_offset_y")] {
                        p[axis] = json!(
                            native::integer(&target, axis)?
                                + if p.get(offset).is_some() {
                                    native::integer(&p, offset)?
                                } else {
                                    0
                                }
                        );
                    }
                    if m == "keyboard.type" {
                        self.check_running(r)?;
                        browser::input(&cfg, &self.root, "mouse.click", &p)?;
                    }
                }

                if m == "screen.capture" {
                    if p.get("x").is_some() {
                        p["region"] =
                            json!({"x":p["x"],"y":p["y"],"width":p["width"],"height":p["height"]});
                    }
                    if p["frontmost_window_only"] == true {
                        p["frontmost_window"] = json!(true)
                    }
                }
                self.check_running(r)?;
                let mut info = if m.starts_with("keyboard.")
                    || m.starts_with("mouse.")
                    || m == "clipboard.paste"
                {
                    browser::input(&cfg, &self.root, m, &p)?
                } else {
                    native::execute(m, &p)?
                };
                if m == "screen.capture" {
                    info["capture_bounds"] = info["bounds"].clone();
                }
                info
            }
        };
        self.check_running(r)?;
        if matches!(m, "app.active" | "window.active")
            && let Some(path) = result["pid"]
                .as_u64()
                .and_then(|pid| native::catalog::process(pid as u32))
        {
            result["suggested_app"] = json!(browser::suggestion(&cfg, &path, &self.root));
        }
        let mut detail = json!({});
        if p["observe"] == true {
            detail["frame"] = native::execute("screen.capture", &json!({"max_dimension":1200}))?;
        }
        let id = self.db.record(s, m, &detail)?;
        if p["observe"] == true {
            return Ok(json!({"result":result,"event_id":id,"frame":detail["frame"]}));
        }
        Ok(result)
    }
}
fn batch(
    req: &Request,
    started: Instant,
    mut execute: impl FnMut(Request) -> Value,
) -> Result<Value> {
    let items = req.params["steps"]
        .as_array()
        .context("batch requires steps")?;
    ensure!(items.len() <= 1000, "batch too large");
    let mut results = vec![];
    let mut failed = 0;
    for (i, step) in items.iter().enumerate() {
        let m = step["method"].as_str().unwrap_or_default();
        let mut result = if matches!(m, "batch" | "daemon.stop" | "") {
            error("invalid_step", "invalid batch method")
        } else {
            let p = step.get("params").cloned().unwrap_or_else(|| json!({}));
            let mut step = Request::new(&req.session, m, p, req.token.clone());
            step.policy = req.policy.clone();
            step.deadline_ms = req.deadline_ms;
            step.operation_id = req.operation_id;
            execute(step)
        };
        result["id"] = step
            .get("id")
            .cloned()
            .unwrap_or_else(|| json!(format!("step-{}", i + 1)));
        let bad = result["ok"] != true;
        results.push(result);
        if bad {
            failed += 1;
            if req.params["stop_on_error"] != false {
                break;
            }
        }
    }
    Ok(
        json!({"results":results,"failed":failed,"executed":results.len(),"requested":items.len(),"stopped_on_error":failed>0&&req.params["stop_on_error"]!=false,"monotonic_ms":started.elapsed().as_millis()}),
    )
}

fn failure(e: anyhow::Error) -> Value {
    let code = e
        .downcast_ref::<ComputeError>()
        .map(ComputeError::code)
        .unwrap_or("command_failed");
    error(code, format!("{e:#}"))
}
fn matches_app(app: &Value, expected: &str) -> bool {
    app["name"]
        .as_str()
        .is_some_and(|n| n.trim_end_matches(".exe").eq_ignore_ascii_case(expected))
}
fn wait(p: &protocol::Wait, check: impl Fn() -> Result<()>) -> Result<Value> {
    if let Some(d) = p.delay_ms {
        ensure!(d <= 60000, "delay too long");
        let end = Instant::now() + Duration::from_millis(d);
        while Instant::now() < end {
            check()?;
            sleep((end.saturating_duration_since(Instant::now())).min(Duration::from_millis(50)));
        }
        return Ok(json!({"delay_ms":d}));
    }
    let timeout = Duration::from_millis(p.timeout_ms.unwrap_or(5000).min(60000));
    let start = Instant::now();
    let mut last = vec![];
    let mut since = start;
    while start.elapsed() < timeout {
        check()?;
        if let Some(name) = p.frontmost.as_deref() {
            if native::active().is_ok_and(|a| matches_app(&a, name)) {
                return Ok(json!({"frontmost":name}));
            }
        } else if let Some(ms) = p.stable_screen_ms {
            let frame = native::frame()?.thumbnail(128, 80).to_luma8().into_raw();
            if frame != last {
                since = Instant::now();
                last = frame;
            }
            if since.elapsed().as_millis() >= ms as u128 {
                return Ok(json!({"stable":true}));
            }
        } else {
            bail!("wait needs delayMs, stableScreenMs or frontmost")
        }
        sleep(Duration::from_millis(
            p.poll_ms.unwrap_or(75).clamp(10, 500),
        ));
    }
    bail!("wait timed out")
}
fn images(m: &str, p: &Value) -> Result<Value> {
    let path = Path::new(field(p, "path")?);
    let (w, h) = image::image_dimensions(path)?;
    if m == "image.info" {
        return Ok(json!({"path":path,"width":w,"height":h}));
    }
    let size = p["chunk_height"].as_u64().unwrap_or(1200);
    let over = p["overlap"].as_u64().unwrap_or(0);
    ensure!(
        size > over && size <= 100000,
        "invalid chunk size or overlap"
    );
    let prefix = p["prefix"].as_str().unwrap_or("part");
    ensure!(valid_name(prefix), "invalid prefix");
    let out = if let Some(d) = p["out_dir"].as_str().or(p["output_dir"].as_str()) {
        PathBuf::from(d)
    } else {
        home()?
            .join("images")
            .join(uuid::Uuid::new_v4().to_string())
    };
    private_dir(&out)?;
    let img = image::open(path)?;
    let mut chunks = vec![];
    for y in (0..h).step_by((size - over) as usize) {
        let file = out.join(format!("{prefix}-{:04}.png", chunks.len() + 1));
        let height = (size as u32).min(h - y);
        img.crop_imm(0, y, w, height).save(&file)?;
        chunks.push(json!({"path":file,"y":y,"height":height,"width":w}));
        if y + height == h {
            break;
        }
    }
    Ok(json!({"chunks":chunks,"width":w,"height":h}))
}
#[cfg(test)]
mod tests;
