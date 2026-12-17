use anyhow::{Context, Result, bail, ensure};
use compute_core::{field, home, private_dir};
use enigo::{Axis, Button, Coordinate::Abs, Direction::*, Enigo, Key, Keyboard, Mouse};
use image::{DynamicImage, imageops::FilterType};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use xcap::{Monitor, Window};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as os;
pub use os::{permissions, session_state};
pub mod catalog;
#[cfg(test)]
mod input_tests;
mod motion;
mod pointer;
pub use pointer::owner as pointer_owner;
pub mod recording;
#[cfg(windows)]
pub use windows::zen_address_focused;

pub fn search_focused_address() -> Result<bool> {
    let element = os::focused()?;
    let name = element["name"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    Ok(element["accepts_text_input"] == true
        && [
            "address",
            "search or enter",
            "search with",
            "enter url",
            "search google",
        ]
        .iter()
        .any(|hint| name.contains(hint)))
}
pub fn search_focused() -> bool {
    os::focused().is_ok_and(|w| {
        let name = w["name"].as_str().unwrap_or_default().to_lowercase();
        w["accepts_text_input"] == true
            && [
                "search",
                "quick switcher",
                "where would you like to go",
                "find or start",
            ]
            .iter()
            .any(|label| name.contains(label))
    })
}
#[cfg(windows)]
pub fn verify_point(w: &Value, x: i32, y: i32) -> Result<()> {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow, WindowFromPoint},
    };
    unsafe {
        let root = GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT);
        compute_core::permit(
            !root.is_null()
                && root == GetForegroundWindow()
                && w["id"].as_str().and_then(|v| v.parse::<usize>().ok()) == Some(root as usize),
            "Pointer is outside the verified foreground window.",
        )
    }
}
#[cfg(not(windows))]
pub fn verify_point(_: &Value, _: i32, _: i32) -> Result<()> {
    compute_core::permit(
        false,
        "Pointer target verification is unavailable on this desktop.",
    )
}
/// Read only document geometry. Never derive the page origin from a toolbar estimate.
pub fn document_bounds() -> Result<Vec<Value>> {
    #[cfg(target_os = "macos")]
    return os::document_bounds();
    #[cfg(not(target_os = "macos"))]
    Ok(
        os::snapshot(&json!({"max_nodes":1200,"max_depth":24,"documents_only":true}))?
            .into_iter()
            .filter(|v| {
                matches!(
                    v["role"].as_str(),
                    Some("Document" | "document web" | "document frame")
                )
            })
            .map(|v| v["bounds"].clone())
            .collect(),
    )
}
pub fn verify_browser_point(w: &Value, x: i32, y: i32) -> Result<()> {
    #[cfg(windows)]
    return verify_point(w, x, y);
    #[cfg(not(windows))]
    {
        let pid = pointer_owner(x, y)?;
        let bounds = &w["bounds"];
        let inside = |k: &str, length: &str, v: i32| -> Result<bool> {
            let origin = integer(bounds, k)?;
            Ok(v >= origin && v < origin.saturating_add(integer(bounds, length)?))
        };
        compute_core::permit(
            w["pid"] == pid
                && inside("x", "width", x)?
                && inside("y", "height", y)?
                && w["id"] == active()?["id"],
            "Point is outside the active browser window.",
        )
    }
}
pub fn windows() -> Result<Vec<Value>> {
    #[cfg(target_os = "linux")]
    if linux::wayland() {
        return linux::windows();
    }
    let mut rows = vec![];
    for w in Window::all()? {
        let Ok(id) = w.id() else { continue };
        rows.push(json!({"id":id.to_string(),"title":w.title().unwrap_or_default(),"name":w.app_name().unwrap_or_default(),"pid":w.pid().unwrap_or_default(),"active":w.is_focused().unwrap_or(false),"bounds":{"x":w.x()?,"y":w.y()?,"width":w.width()?,"height":w.height()?}}));
    }
    Ok(rows)
}
pub fn active() -> Result<Value> {
    windows()?
        .into_iter()
        .find(|w| w["active"] == true)
        .context("no active window")
}
pub fn state() -> Result<Value> {
    let w = active().unwrap_or_default();
    let m = primary()?;
    Ok(
        json!({"frontmost_app":w,"frontmost_window_bounds":w["bounds"],"active_window":w,"screen":{"width":m.width()?,"height":m.height()?},"desktop":session_state()?,"focused_element":os::focused().unwrap_or_default()}),
    )
}
fn primary() -> Result<Monitor> {
    Monitor::all()?
        .into_iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .context("no primary monitor")
}
pub fn frame() -> Result<DynamicImage> {
    Ok(DynamicImage::ImageRgba8(primary()?.capture_image()?))
}
fn screenshot(p: &Value) -> Result<Value> {
    let monitor = primary()?;
    let mut img = DynamicImage::ImageRgba8(monitor.capture_image()?);
    let sx = monitor.width()? as f64 / img.width() as f64;
    let sy = monitor.height()? as f64 / img.height() as f64;
    let mut x = monitor.x()?;
    let mut y = monitor.y()?;
    let region = if p["frontmost_window"] == true || p["frontmost_window_only"] == true {
        active()?["bounds"].clone()
    } else {
        p["region"].clone()
    };
    if !region.is_null() {
        let (rx, ry) = point(&region, "x", "y")?;
        let w = integer(&region, "width")?;
        let h = integer(&region, "height")?;
        ensure!(
            rx >= x
                && ry >= y
                && w > 0
                && h > 0
                && i64::from(rx) + i64::from(w) <= i64::from(x) + i64::from(monitor.width()?)
                && i64::from(ry) + i64::from(h) <= i64::from(y) + i64::from(monitor.height()?),
            "region outside primary monitor"
        );
        img = img.crop_imm(
            ((rx - x) as f64 / sx) as u32,
            ((ry - y) as f64 / sy) as u32,
            (w as f64 / sx) as u32,
            (h as f64 / sy) as u32,
        );
        x = rx;
        y = ry;
    }
    let (w, h) = (
        (img.width() as f64 * sx).round(),
        (img.height() as f64 * sy).round(),
    );
    let max = p["max_dimension"].as_u64().unwrap_or(0).min(16384) as u32;
    if max > 0 && img.width().max(img.height()) > max {
        img = img.resize(max, max, FilterType::Triangle);
    }
    let path = if let Some(path) = p["path"].as_str() {
        PathBuf::from(path)
    } else {
        let dir = home()?.join("captures");
        private_dir(&dir)?;
        dir.join(format!("{}.png", uuid::Uuid::new_v4()))
    };
    img.save(&path)?;
    Ok(
        json!({"path":path,"width":img.width(),"height":img.height(),"bounds":{"x":x,"y":y,"width":w,"height":h},"screen_bounds":{"x":x,"y":y,"width":w,"height":h}}),
    )
}
pub fn integer(p: &Value, key: &str) -> Result<i32> {
    let n = p[key]
        .as_f64()
        .with_context(|| format!("missing numeric {key}"))?;
    ensure!(n.abs() <= 1000000., "{key} out of range");
    Ok(n.round() as i32)
}
fn point(p: &Value, x: &str, y: &str) -> Result<(i32, i32)> {
    Ok((integer(p, x)?, integer(p, y)?))
}
pub const BROWSER_BACK: &str = if cfg!(target_os = "macos") {
    "cmd+["
} else {
    "alt+left"
};
fn key(s: &str) -> Result<Key> {
    use Key::*;
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "primary" if cfg!(target_os = "macos") => Meta,
        "primary" => Control,
        "cmd" | "command" | "meta" | "win" | "super" => Meta,
        "control" | "ctrl" => Control,
        "shift" => Shift,
        "alt" | "option" => Alt,
        "enter" | "return" => Return,
        "escape" | "esc" => Escape,
        "backspace" => Backspace,
        "delete" | "del" => Delete,
        "left" => LeftArrow,
        "right" => RightArrow,
        "up" => UpArrow,
        "down" => DownArrow,
        "tab" => Tab,
        "space" => Space,
        "home" => Home,
        "end" => End,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        "f1" => F1,
        "f2" => F2,
        "f3" => F3,
        "f4" => F4,
        "f5" => F5,
        "f6" => F6,
        "f7" => F7,
        "f8" => F8,
        "f9" => F9,
        "f10" => F10,
        "f11" => F11,
        "f12" => F12,
        k if k.chars().count() == 1 => Unicode(k.chars().next().unwrap()),
        _ => bail!("unknown key {s}"),
    })
}
fn press(e: &mut impl Keyboard, s: &str, hold: u64) -> Result<()> {
    let keys = s.split('+').map(key).collect::<Result<Vec<_>>>()?;
    for &k in &keys {
        e.key(k, Press)?;
    }
    sleep(Duration::from_millis(hold.min(10000)));
    for &k in keys.iter().rev() {
        e.key(k, Release)?;
    }
    Ok(())
}
pub fn typing_delay(p: &Value, ch: char) -> Duration {
    let base = if ch.is_whitespace() { 95 } else { 65 };
    Duration::from_millis(motion::timing(p, "hold_ms", base, 0).min(10000))
}
type InputGuard<'a> = dyn FnMut(Option<(i32, i32)>) -> Result<()> + 'a;
fn motion(
    guard: &mut InputGuard<'_>,
    e: &mut impl Mouse,
    (x, y): (i32, i32),
    p: &Value,
) -> Result<()> {
    if let Ok(start) = e.location() {
        let plan = motion::Path::new(start, (x, y), p);
        let mut previous = start;
        let began = Instant::now();
        for i in 1..plan.steps {
            if plan.duration == 0 {
                break;
            }
            let pos = plan.point(i);
            if pos == previous || pos == (x, y) {
                continue;
            }
            let interval = plan.duration / plan.steps;
            let due = Duration::from_millis(
                plan.duration * (i - 1) / plan.steps + motion::delay(interval, plan.spread),
            );
            sleep(due.saturating_sub(began.elapsed()));
            guard(Some(pos))?;
            e.move_mouse(pos.0, pos.1, Abs)?;
            previous = pos;
        }
        sleep(Duration::from_millis(plan.duration).saturating_sub(began.elapsed()));
    }
    guard(Some((x, y)))?;
    e.move_mouse(x, y, Abs)?;
    Ok(())
}
fn wheel(delta: i32, vertical: bool) -> i32 {
    let n = ((delta as f64 / 120.).round() as i32).abs().max(1) * delta.signum();
    if vertical { -n } else { n }
}
thread_local! {
    // Retain the Linux selection owner and portal connection between daemon requests.
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> = const { std::cell::RefCell::new(None) };
    static INPUT: std::cell::RefCell<Option<Enigo>> = const { std::cell::RefCell::new(None) };
}

fn clipboard<T>(op: impl FnOnce(&mut arboard::Clipboard) -> Result<T>) -> Result<T> {
    CLIPBOARD.with_borrow_mut(|cell| {
        if cell.is_none() {
            *cell = Some(arboard::Clipboard::new()?);
        }
        op(cell.as_mut().unwrap())
    })
}
pub fn checked_input(
    method: &str,
    p: &Value,
    mut check: impl FnMut(Option<(i32, i32)>) -> Result<()>,
) -> Result<Value> {
    let guard = &mut check;
    // Enigo opens every compiled backend, including the remote desktop portal
    // on X11. Select one session before opening any input connections.
    #[cfg(target_os = "linux")]
    if !linux::wayland() {
        return x11::input(method, p, guard);
    }
    INPUT.with_borrow_mut(|cell| {
        if cell.is_none() {
            let connect = || {
                Enigo::new(&enigo::Settings {
                    open_prompt_to_get_permissions: false,
                    ..Default::default()
                })
            };
            #[cfg(target_os = "linux")]
            // Enigo 0.6 unwraps errors from the portal, including denied requests.
            let connection = std::panic::catch_unwind(connect).map_err(|_| {
                anyhow::anyhow!("Wayland remote desktop portal unavailable or access denied")
            })?;
            #[cfg(not(target_os = "linux"))]
            let connection = connect();
            *cell = Some(connection?);
        }
        let result = deliver(cell.as_mut().unwrap(), method, p, guard);
        if result.is_err() {
            *cell = None;
        }
        result
    })
}
fn deliver(
    e: &mut (impl Mouse + Keyboard),
    method: &str,
    p: &Value,
    guard: &mut InputGuard<'_>,
) -> Result<Value> {
    let b = match p["button"].as_str().unwrap_or("left") {
        "left" => Button::Left,
        "middle" => Button::Middle,
        "right" => Button::Right,
        _ => bail!("invalid button"),
    };
    let hold = motion::timing(p, "hold_ms", 62, 0).min(10000);
    match method {
        "mouse.click" | "mouse.move" => {
            let pos = point(p, "x", "y")?;
            if method == "mouse.click" && p["park_before_click"] == true {
                let (w, h) = if let Ok(dim) = e.main_display() {
                    dim
                } else {
                    let monitor = primary()?;
                    (monitor.width()? as i32, monitor.height()? as i32)
                };
                let x = p["park_x_fraction"]
                    .as_f64()
                    .unwrap_or(0.86)
                    .clamp(0., 0.99);
                let y = p["park_y_fraction"]
                    .as_f64()
                    .unwrap_or(0.48)
                    .clamp(0., 0.99);
                motion(
                    guard,
                    e,
                    ((w as f64 * x) as i32, (h as f64 * y) as i32),
                    &json!({"duration_ms":p["park_duration_ms"],"humanize":p["humanize"],
                        "jitter":p["jitter"],"instant":p["instant"],"motion":p["motion"]}),
                )?;
            }
            motion(guard, e, pos, p)?;
            if method == "mouse.click" {
                let n = p["count"]
                    .as_u64()
                    .or(p["click_count"].as_u64())
                    .unwrap_or(1);
                ensure!((1..=10).contains(&n), "invalid click count");
                sleep(Duration::from_millis(
                    motion::timing(p, "pre_click_settle_ms", 70, 0).min(2000),
                ));
                for i in 0..n {
                    if i > 0 && motion::jitter(p) > 0. {
                        sleep(Duration::from_millis(motion::delay(90, motion::jitter(p))));
                    }
                    guard(Some(e.location()?))?;
                    e.button(b, Press)?;
                    sleep(Duration::from_millis(
                        motion::timing(p, "click_hold_ms", 83, 30).min(5000),
                    ));
                    e.button(b, Release)?;
                }
            }
        }
        "mouse.down" => {
            guard(Some(e.location()?))?;
            e.button(b, Press)?
        }
        "mouse.up" => {
            guard(Some(e.location()?))?;
            e.button(b, Release)?
        }
        "mouse.drag" => {
            let from = point(p, "from_x", "from_y")?;
            let to = point(p, "to_x", "to_y")?;
            motion(guard, e, from, p)?;
            guard(Some(e.location()?))?;
            e.button(b, Press)?;
            let r = motion(guard, e, to, p);
            e.button(b, Release)?;
            r?;
        }
        "keyboard.press" => {
            let keys = if let Some(a) = p["keys"].as_array() {
                a.iter()
                    .map(|k| k.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("+")
            } else {
                field(p, "keys")?.to_string()
            };
            guard(None)?;
            press(e, &keys, hold)?;
        }
        "keyboard.type" if p["paste"] != true => {
            let text = p["text"].as_str().context("missing text")?;
            guard(None)?;
            if text.chars().count() <= 1 && p["hold_ms"].is_null() {
                e.text(text)?
            } else {
                for (i, c) in text.chars().enumerate() {
                    if i > 0 {
                        sleep(typing_delay(p, c));
                    }
                    guard(None)?;
                    e.text(&c.to_string())?;
                }
            }
        }
        "keyboard.type" | "clipboard.paste" => {
            guard(None)?;
            if method == "keyboard.type" || p.get("text").is_some() {
                clipboard(|clip| Ok(clip.set_text(p["text"].as_str().context("missing text")?)?))?;
            }
            guard(None)?;
            press(
                e,
                if cfg!(target_os = "macos") {
                    "Cmd+V"
                } else {
                    "Ctrl+V"
                },
                hold,
            )?;
            sleep(Duration::from_millis(50));
        }
        "mouse.scroll" => {
            if p.get("x").is_some() {
                motion(guard, e, point(p, "x", "y")?, p)?;
            }
            for (key, alias, axis) in [
                ("dy", "delta_y", Axis::Vertical),
                ("dx", "delta_x", Axis::Horizontal),
            ] {
                let v = p[key].as_i64().or(p[alias].as_i64()).unwrap_or(0);
                ensure!((-10000..=10000).contains(&v), "scroll out of range");
                // Convert signed wheel deltas to notches. Positive vertical deltas mean up.
                let mut left = wheel(v as i32, key == "dy");
                let step = if p["humanize"] == false {
                    10000
                } else {
                    let units = p["max_gesture_delta"]
                        .as_i64()
                        .or(p["max_scroll_gesture_delta"].as_i64())
                        .unwrap_or(120)
                        .clamp(1, 10000);
                    ((units + 119) / 120) as i32
                };
                let pauses = left.abs().saturating_sub(1) / step;
                let pause =
                    p["duration_ms"].as_u64().unwrap_or(80).min(10000) / (pauses.max(1) as u64);
                while left != 0 {
                    let delta = left.clamp(-step, step);
                    guard(Some(e.location()?))?;
                    e.scroll(delta, axis)?;
                    left -= delta;
                    if left != 0 {
                        let spread = if p["duration_ms"].is_number() {
                            0.
                        } else {
                            motion::jitter(p)
                        };
                        sleep(Duration::from_millis(motion::delay(pause, spread)))
                    }
                }
            }
        }
        _ => bail!("unknown input method {method}"),
    }
    Ok(json!({"performed":method}))
}
pub fn execute(method: &str, p: &Value) -> Result<Value> {
    match method {
        "desktop.state" => state(),
        "desktop.permissions" => permissions(p["request"] == true),
        "desktop.status" => session_state(),
        "desktop.open_permissions" => os::open_permissions(p["pane"].as_str().unwrap_or_default()),
        "desktop.wake" => os::wake(),
        "screen.capture" => screenshot(p),
        "screen.snapshot" => {
            let mut refs = os::snapshot(p)?;
            let mut text = String::new();
            for (i, r) in refs.iter_mut().enumerate() {
                let id = format!("e{}", i + 1);
                r["ref"] = json!(id);
                text.push_str(&format!("@{} {} {}\n", id, r["role"], r["name"]));
            }
            Ok(json!({"refs":refs,"text":text,"frontmost_app":active().unwrap_or_default()}))
        }
        "app.active" | "window.active" => active(),
        "window.list" => {
            let query = p["app"].as_str().unwrap_or("").to_lowercase();
            let list = windows()?
                .into_iter()
                .filter(|w| {
                    w["name"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
                })
                .collect::<Vec<_>>();
            Ok(json!({"windows":list}))
        }
        "app.activate" | "window.activate" | "window.close" | "window.bounds" => {
            let id = if let Some(pid) = p["pid"].as_u64() {
                windows()?
                    .into_iter()
                    .find(|w| w["pid"] == pid)
                    .context("window not found")?["id"]
                    .clone()
            } else if p.get("id").is_some() {
                p["id"].clone()
            } else {
                active()?["id"].clone()
            };
            os::window(method, id.as_str().context("invalid window id")?, p)
        }
        "app.launch" => {
            let q = field(p, "name")?;
            if let Some(w) = windows()?.iter().find(|w| {
                w["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(q))
            }) {
                os::window("window.activate", field(w, "id")?, p)?;
                return Ok(w.clone());
            }
            os::launch(q)
        }
        "clipboard.read" => Ok(json!({"text":clipboard(|clip| Ok(clip.get_text()?))?})),
        "clipboard.write" => {
            clipboard(|clip| Ok(clip.set_text(p["text"].as_str().context("missing text")?)?))?;
            Ok(json!({"written":true}))
        }
        _ => bail!("Input requires a checked delivery path"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chord_keys() {
        for s in ["Cmd", "Ctrl", "Alt", "shift", "f12", "space", "return", "A"] {
            assert!(key(s).is_ok())
        }
        assert_eq!(
            key("primary").unwrap(),
            if cfg!(target_os = "macos") {
                Key::Meta
            } else {
                Key::Control
            }
        );
        assert!(key("invalid").is_err())
    }
    #[test]
    fn numeric_validation() {
        assert!(integer(&json!({"x":1e20}), "x").is_err());
        assert_eq!(point(&json!({"x":2,"y":-4}), "x", "y").unwrap(), (2, -4))
    }
}
