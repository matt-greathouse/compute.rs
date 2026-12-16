use anyhow::{Context, Result, bail, ensure};
use compute_core::*;
use compute_platform as native;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};
mod browser;
mod targets;
const METHODS: &str = "ping capabilities schema shutdown control_session_acquire control_session_resume control_session_renew control_session_release control_session_status control_session_metrics control_session_events batch desktop_session_state desktop_wake state permissions open_permissions app_active app_launch app_activate_pid window_active window_list window_activate window_close window_bounds snapshot screenshot observe_events observe_frames get target_find target_resolve target_explain click mouse_down mouse_up mouse_move mouse_drag scroll press type clipboard_read clipboard_write clipboard_paste image_info image_split open_url browser_eval wait llm_chat";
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
        if req.version != 1 || !valid_name(&req.session) || !req.params.is_object() {
            return error(
                "invalid_request",
                "expected protocol v1, valid session and object params",
            );
        }
        let _span =
            tracing::info_span!("dispatch",method=%req.method,session=%req.session).entered();
        match self.dispatch(req) {
            Ok(d) => ok(d),
            Err(e) => {
                let msg = e.to_string();
                let code = match msg.as_str() {
                    "desktop busy" => "desktop_busy",
                    "active desktop lease required" | "invalid lease token" | "no active lease" => {
                        "invalid_lease"
                    }
                    "unknown method" => "unknown_method",
                    _ => "command_failed",
                };
                error(code, format!("{e:#}"))
            }
        }
    }
    fn batch(&mut self, req: &Request) -> Result<Value> {
        let items = req.params["steps"]
            .as_array()
            .context("batch requires steps")?;
        ensure!(items.len() <= 1000, "batch too large");
        let mut results = vec![];
        let mut failed = 0;
        for (i, step) in items.iter().enumerate() {
            let m = step["method"].as_str().unwrap_or_default();
            let mut result = if matches!(m, "batch" | "shutdown" | "") {
                error("invalid_step", "invalid batch method")
            } else {
                let p = step.get("params").cloned().unwrap_or_else(|| json!({}));
                self.handle(&Request::new(&req.session, m, p, req.token.clone()))
            };
            result["id"] = step
                .get("id")
                .cloned()
                .unwrap_or_else(|| json!(format!("step-{}", i + 1)));
            let bad = result["ok"] != true;
            results.push(result);
            if bad {
                failed += 1;
                if req.params["stopOnError"] != false {
                    break;
                }
            }
        }
        Ok(
            json!({"results":results,"failed":failed,"executed":results.len(),"requested":items.len(),"stoppedOnError":failed>0&&req.params["stopOnError"]!=false,"monotonicMs":self.started.elapsed().as_millis()}),
        )
    }
    fn dispatch(&mut self, r: &Request) -> Result<Value> {
        let s = &r.session;
        let m = r.method.as_str();
        let mut p = r.params.clone();
        let token = r.token.as_deref();
        ensure!(METHODS.split_whitespace().any(|k| m == k), "unknown method");
        match m {
            "ping" => {
                return Ok(
                    json!({"message":"pong","session":s,"version":env!("CARGO_PKG_VERSION"),"pid":std::process::id()}),
                );
            }
            "schema" | "capabilities" => {
                return Ok(
                    json!({"version":1,"methods":METHODS.split_whitespace().collect::<Vec<_>>(),"platform":std::env::consts::OS,"permissions":native::permissions(false).ok(),"lease":"desktop:local","runtime":std::env::current_exe()?}),
                );
            }
            "shutdown" => return Ok(json!({"stopping":true})),
            "batch" => return self.batch(r),
            "permissions" if p["request"] != true => return native::permissions(false),
            "control_session_events" => {
                return self.db.events(s, p["limit"].as_i64().unwrap_or(50));
            }
            _ if m.starts_with("control_session_") => {
                return self.db.control(s, &m[16..], &p, token);
            }
            "wait"
                if p["delayMs"].as_u64().is_some_and(|n| n <= 1000)
                    && p.get("frontmost").is_none()
                    && p.get("stableScreenMs").is_none() =>
            {
                return wait(&p);
            }
            _ => self.db.authorize(s, token)?,
        }
        let dir = self.root.join("sessions").join(s);
        private_dir(&dir)?;
        let refs_path = dir.join("refs.json");
        let refs = || -> Result<Vec<Value>> {
            if !refs_path.exists() {
                return Ok(vec![]);
            }
            Ok(serde_json::from_slice(&std::fs::read(&refs_path)?)?)
        };
        let result = match m {
            "snapshot" => {
                let v = native::execute(m, &p)?;
                write_json(&refs_path, &v["refs"])?;
                v
            }
            "get" => {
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
            "target_find" => json!({"candidates":targets::find(field(&p,"query")?,&refs()?)}),
            "target_resolve" | "target_explain" => targets::resolve(&p, &refs()?)?,
            "wait" => wait(&p)?,
            "observe_events" | "observe_frames" => {
                let events = self.db.events(s, p["limit"].as_i64().unwrap_or(50))?;
                if m == "observe_frames" {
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
            "image_info" | "image_split" => images(m, &p)?,
            "llm_chat" => compute_inference::chat(&Settings::at(&self.root)?, &p, None)?,
            "browser_eval" | "open_url" => browser::run(m, &p, &self.root)?,
            _ => {
                if let Some(pid) = p.get("focusPid") {
                    ensure!(
                        pid.as_u64().is_some_and(|n| n > 0) && native::active()?["pid"] == *pid,
                        "focus guard failed"
                    );
                }
                if let Some(expected) = p["focus"].as_str().or(p["focusApp"].as_str()) {
                    ensure!(
                        matches_app(&native::active()?, expected),
                        "focus guard failed"
                    )
                }
                if m == "mouse_drag" {
                    for key in ["from", "to"] {
                        if let Some(spec) = p[key].as_str() {
                            let pos = targets::resolve(&json!({"target":spec}), &refs()?)?;
                            p[format!("{key}X")] = pos["x"].clone();
                            p[format!("{key}Y")] = pos["y"].clone();
                        }
                    }
                }
                if m == "click"
                    || p["at"].is_string() && p["anchor"] != false
                    || m == "type" && p["target"].is_string()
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
                    for (axis, offset) in [("x", "atOffsetX"), ("y", "atOffsetY")] {
                        p[axis] = json!(
                            native::integer(&target, axis)?
                                + if p.get(offset).is_some() {
                                    native::integer(&p, offset)?
                                } else {
                                    0
                                }
                        );
                    }
                    if m == "type" {
                        native::execute("click", &p)?;
                    }
                }

                if m == "screenshot" {
                    if p.get("x").is_some() {
                        p["region"] =
                            json!({"x":p["x"],"y":p["y"],"width":p["width"],"height":p["height"]});
                    }
                    if p["frontmostWindowOnly"] == true {
                        p["frontmostWindow"] = json!(true)
                    }
                }
                let mut info = native::execute(m, &p)?;
                if m == "screenshot" {
                    info["captureBounds"] = info["bounds"].clone();
                }
                info
            }
        };
        let mut detail = json!({});
        if p["observe"] == true {
            detail["frame"] = native::execute("screenshot", &json!({"maxDimension":1200}))?;
        }
        let id = self.db.record(s, m, &detail)?;
        if p["observe"] == true {
            return Ok(json!({"result":result,"eventId":id,"frame":detail["frame"]}));
        }
        Ok(result)
    }
}
fn matches_app(app: &Value, expected: &str) -> bool {
    app["name"]
        .as_str()
        .is_some_and(|n| n.trim_end_matches(".exe").eq_ignore_ascii_case(expected))
}
fn wait(p: &Value) -> Result<Value> {
    if let Some(d) = p["delayMs"].as_u64() {
        ensure!(d <= 60000, "delay too long");
        sleep(Duration::from_millis(d));
        return Ok(json!({"delayMs":d}));
    }
    let timeout = Duration::from_millis(p["timeoutMs"].as_u64().unwrap_or(5000).min(60000));
    let start = Instant::now();
    let mut last = vec![];
    let mut since = start;
    while start.elapsed() < timeout {
        if let Some(name) = p["frontmost"].as_str() {
            if native::active().is_ok_and(|a| matches_app(&a, name)) {
                return Ok(json!({"frontmost":name}));
            }
        } else if let Some(ms) = p["stableScreenMs"].as_u64() {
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
        sleep(Duration::from_millis(75));
    }
    bail!("wait timed out")
}
fn images(m: &str, p: &Value) -> Result<Value> {
    let path = Path::new(field(p, "path")?);
    let (w, h) = image::image_dimensions(path)?;
    if m == "image_info" {
        return Ok(json!({"path":path,"width":w,"height":h}));
    }
    let size = p["chunkHeight"].as_u64().unwrap_or(1200);
    let over = p["overlap"].as_u64().unwrap_or(0);
    ensure!(
        size > over && size <= 100000,
        "invalid chunk size or overlap"
    );
    let prefix = p["prefix"].as_str().unwrap_or("part");
    ensure!(valid_name(prefix), "invalid prefix");
    let out = if let Some(d) = p["outDir"].as_str().or(p["outputDir"].as_str()) {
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
