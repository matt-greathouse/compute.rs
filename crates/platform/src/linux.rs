use super::*;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedObjectPath,
};
type Node = (String, OwnedObjectPath);
pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}
fn tool() -> &'static str {
    if wayland() { "kdotool" } else { "xdotool" }
}
pub(super) fn run(name: &str, args: &[&str]) -> Result<String> {
    let r = Command::new(name)
        .args(args)
        .output()
        .with_context(|| format!("missing {name}"))?;
    ensure!(
        r.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    Ok(String::from_utf8(r.stdout)?.trim().to_string())
}
fn accessibility() -> Result<Connection> {
    let session = Connection::session()?;
    let bus = Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus")?;
    let address: String = bus.call("GetAddress", &())?;
    Ok(zbus::blocking::connection::Builder::address(address.as_str())?.build()?)
}
pub fn permissions(_: bool) -> Result<Value> {
    let display = wayland() || std::env::var_os("DISPLAY").is_some();
    let kde = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .contains("KDE");
    Ok(
        json!({"accessibility":accessibility().is_ok(),"display":display,"screen_capture":if wayland(){None}else{Some(primary().is_ok())},"portal_required":wayland(),"target_desktop":display&&(!wayland()||kde),"recording":run("gst-inspect-1.0",&["x264enc"]).is_ok(),"input_backend":if wayland(){"libei"}else{"x11"},"window_tool":tool(),"window_management":run(tool(),&["getactivewindow"]).is_ok()}),
    )
}
pub fn open_permissions(_: &str) -> Result<Value> {
    ensure!(
        wayland(),
        "enable the desktop accessibility service in system settings"
    );
    Command::new("systemsettings").spawn()?;
    Ok(json!({"opened":true}))
}
pub fn session_state() -> Result<Value> {
    let state = run(
        "loginctl",
        &["show-session", "self", "-p", "LockedHint", "--value"],
    )?;
    ensure!(state == "yes" || state == "no", "lock state unknown");
    Ok(
        json!({"detection_supported":true,"status":if state=="yes"{"locked"}else{"ready"},"ready":state=="no","screen_locked":state=="yes"}),
    )
}
pub fn wake() -> Result<Value> {
    if wayland() {
        run("kscreen-doctor", &["--dpms", "on"])?;
    } else {
        run("xset", &["dpms", "force", "on"])?;
    }
    session_state()
}
pub fn launch(q: &str) -> Result<Value> {
    let c = Command::new(q).spawn()?;
    Ok(json!({"pid":c.id(),"name":q}))
}
pub fn windows() -> Result<Vec<Value>> {
    let active = run(tool(), &["getactivewindow"])?;
    let mut out = vec![];
    for id in run(tool(), &["search", "--name", ".*"])?.lines() {
        let title = run(tool(), &["getwindowname", id]).unwrap_or_default();
        let pid = run(tool(), &["getwindowpid", id])
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or_default();
        let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        let mut bounds = json!({});
        if let Ok(text) = run(tool(), &["getwindowgeometry", "--shell", id]) {
            for line in text.lines() {
                if let Some((key, num)) = line.split_once('=')
                    && let Ok(v) = num.parse::<i32>()
                {
                    bounds[key.to_ascii_lowercase()] = json!(v);
                }
            }
        }
        out.push(json!({"id":id,"active":active==id,"title":title,"name":name.trim(),"pid":pid,"bounds":bounds}));
    }
    Ok(out)
}
pub fn window(op: &str, id: &str, p: &Value) -> Result<Value> {
    ensure!(
        super::windows()?.iter().any(|w| w["id"] == id),
        "unknown window"
    );
    match op {
        "window.close" => run(tool(), &["windowclose", id])?,
        "window.bounds" => {
            let (x, y) = point(p, "x", "y")?;
            let (w, h) = point(p, "width", "height")?;
            ensure!(w > 0 && h > 0, "invalid bounds");
            run(tool(), &["windowmove", id, &x.to_string(), &y.to_string()])?;
            run(tool(), &["windowsize", id, &w.to_string(), &h.to_string()])?
        }
        _ => run(tool(), &["windowactivate", id])?,
    };
    Ok(json!({"id":id}))
}
fn children(bus: &Connection, node: &Node) -> Result<Vec<Node>> {
    Ok(Proxy::new(
        bus,
        node.0.as_str(),
        node.1.as_str(),
        "org.a11y.atspi.Accessible",
    )?
    .call("GetChildren", &())?)
}
pub fn snapshot(p: &Value) -> Result<Vec<Value>> {
    let bus = accessibility()?;
    let active = active()?;
    let pid = active["pid"].as_u64().context("no active pid")? as u32;
    let root = (
        "org.a11y.atspi.Registry".into(),
        OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root")?,
    );
    let dbus = Proxy::new(
        &bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )?;
    let mut queue = std::collections::VecDeque::new();
    for app in children(&bus, &root)? {
        let process: u32 = dbus
            .call("GetConnectionUnixProcessID", &(app.0.as_str(),))
            .unwrap_or(0);
        if process == pid {
            queue.push_back((app, 0));
        }
    }
    ensure!(
        !queue.is_empty(),
        "no AT-SPI tree for foreground application"
    );
    let mut out = vec![];
    let limit = p["max_nodes"].as_u64().unwrap_or(700).min(5000);
    for _ in 0..limit {
        let Some((node, depth)) = queue.pop_front() else {
            break;
        };
        let acc = Proxy::new(
            &bus,
            node.0.as_str(),
            node.1.as_str(),
            "org.a11y.atspi.Accessible",
        )?;
        let role: String = acc.call("GetRoleName", &()).unwrap_or_default();
        if p["documents_only"] == true
            && !matches!(role.as_str(), "document frame" | "document web")
        {
            if depth < p["max_depth"].as_u64().unwrap_or(24) {
                queue.extend(
                    children(&bus, &node)
                        .unwrap_or_default()
                        .into_iter()
                        .take(limit as usize)
                        .map(|child| (child, depth + 1)),
                );
            }
            continue;
        }
        let name: String = acc.get_property("Name").unwrap_or_default();
        let state: Vec<u32> = acc.call("GetState", &()).unwrap_or_default();
        let bits = state.first().copied().unwrap_or_default();
        let component = Proxy::new(
            &bus,
            node.0.as_str(),
            node.1.as_str(),
            "org.a11y.atspi.Component",
        )?;
        let rect: Option<(i32, i32, i32, i32)> = component.call("GetExtents", &(0u32,)).ok();
        let bounds = rect
            .filter(|(x, y, w, h)| *w > 0 && *h > 0 && *x > i32::MIN && *y > i32::MIN)
            .map(|(x, y, w, h)| json!({"x":x,"y":y,"width":w,"height":h}));
        if p["interactive_only"] != true || bits & (1 << 11) != 0 {
            out.push(json!({"name":name,"role":role,"bounds":bounds,"source":"atspi","pid":pid,"focused":bits&(1<<12)!=0,"accepts_text_input":bits&(1<<7)!=0}));
        }
        if p["documents_only"] != true && depth < p["max_depth"].as_u64().unwrap_or(8).min(32) {
            queue.extend(
                children(&bus, &node)
                    .unwrap_or_default()
                    .into_iter()
                    .take(limit as usize)
                    .map(|child| (child, depth + 1)),
            )
        }
    }
    Ok(out)
}
pub fn focused() -> Result<Value> {
    snapshot(&json!({"interactive_only":true}))?
        .into_iter()
        .find(|v| v["focused"] == true)
        .context("no focused element")
}
