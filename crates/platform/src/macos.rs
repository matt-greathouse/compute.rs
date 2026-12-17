use super::*;
fn script(src: &str, args: &[&str]) -> Result<String> {
    let r = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(src)
        .args(args)
        .output()?;
    ensure!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    Ok(String::from_utf8(r.stdout)?.trim().into())
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}
pub fn permissions(request: bool) -> Result<Value> {
    // These preflight calls neither create nor retain handles.
    let accessibility = unsafe { AXIsProcessTrusted() };
    let capture = unsafe {
        if request {
            CGRequestScreenCaptureAccess()
        } else {
            CGPreflightScreenCaptureAccess()
        }
    };
    if request && !accessibility {
        open_permissions("accessibility")?;
    }
    Ok(json!({"accessibility":accessibility,"screen_capture":capture}))
}
pub fn open_permissions(pane: &str) -> Result<Value> {
    let key = if pane == "screen_capture" {
        "ScreenCapture"
    } else {
        "Accessibility"
    };
    Command::new("open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_{key}"
        ))
        .spawn()?;
    Ok(json!({"opened":true}))
}
pub fn session_state() -> Result<Value> {
    let r = Command::new("ioreg").args(["-n", "Root", "-d1"]).output()?;
    ensure!(r.status.success(), "cannot inspect console");
    let text = String::from_utf8_lossy(&r.stdout);
    let locked = text.contains("\"CGSSessionScreenIsLocked\"=Yes");
    let saver = Command::new("pgrep")
        .args(["-x", "ScreenSaverEngine"])
        .output()?
        .status
        .success();
    let display = Command::new("ioreg")
        .args(["-r", "-n", "IODisplayWrangler", "-d", "1"])
        .output()?;
    let asleep = String::from_utf8_lossy(&display.stdout).contains("\"CurrentPowerState\"=1");
    let status = if locked {
        "locked"
    } else if saver {
        "screensaver"
    } else if asleep {
        "display_asleep"
    } else {
        "ready"
    };
    Ok(
        json!({"detection_supported":true,"status":status,"screen_locked":locked,"screen_saver_active":saver,"display_asleep":asleep,"ready":status=="ready"}),
    )
}
pub fn wake() -> Result<Value> {
    ensure!(
        Command::new("caffeinate")
            .args(["-u", "-t", "1"])
            .status()?
            .success(),
        "wake failed"
    );
    session_state()
}
pub fn launch(q: &str) -> Result<Value> {
    let mut c = Command::new("open");
    c.arg(if q.contains('.') && !q.ends_with(".app") {
        "-b"
    } else {
        "-a"
    })
    .arg(q);
    ensure!(c.status()?.success(), "cannot open app");
    Ok(json!({"name":q}))
}
pub fn window(op: &str, id: &str, p: &Value) -> Result<Value> {
    let list = super::windows()?;
    let w = list
        .iter()
        .find(|w| w["id"] == id)
        .context("window not found")?;
    let args = [
        op,
        &w["pid"].to_string(),
        w["title"].as_str().unwrap_or(""),
        &p["x"].to_string(),
        &p["y"].to_string(),
        &p["width"].to_string(),
        &p["height"].to_string(),
    ];
    script(
        r#"on run argv
 set actionName to item 1 of argv
 set processId to item 2 of argv as integer
 set caption to item 3 of argv
 tell application "System Events"
  tell first application process whose unix id is processId
   set foundWindow to first window whose name is caption
   if actionName is "window.close" then
    perform action "AXPress" of (value of attribute "AXCloseButton" of foundWindow)
   else if actionName is "window.bounds" then
    set position of foundWindow to {item 4 of argv as integer, item 5 of argv as integer}
    set size of foundWindow to {item 6 of argv as integer, item 7 of argv as integer}
   else
    set frontmost to true
    perform action "AXRaise" of foundWindow
   end if
  end tell
 end tell
end run"#,
        &args,
    )?;
    Ok(json!({"id":id}))
}
pub fn focused() -> Result<Value> {
    let value = script(
        r#"tell application "System Events" to tell first application process whose frontmost is true
    set elementRef to value of attribute "AXFocusedUIElement"
    set fieldName to ""
    try
        set fieldName to description of elementRef as text
    end try
    try
        set fieldName to fieldName & " " & (value of attribute "AXPlaceholderValue" of elementRef as text)
    end try
    return (role of elementRef as text) & "|" & fieldName
 end tell"#,
        &[],
    )?;
    let (role, name) = value.split_once('|').unwrap_or((&value, ""));
    Ok(
        json!({"available":true,"name":name,"role":role,"accepts_text_input":matches!(role,"AXTextField"|"AXTextArea"|"AXSearchField")}),
    )
}
pub fn document_bounds() -> Result<Vec<Value>> {
    let text = script(
        r#"set output to ""
 tell application "System Events" to tell first application process whose frontmost is true
  repeat with elem in (entire contents of front window)
   try
    if role of elem is "AXWebArea" then
     set {x1,y1} to position of elem
     set {w,h} to size of elem
     set output to output & x1 & tab & y1 & tab & w & tab & h & linefeed
    end if
   end try
  end repeat
 end tell
 return output"#,
        &[],
    )?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let values = line
                .split_whitespace()
                .map(str::parse::<i32>)
                .collect::<std::result::Result<Vec<_>, _>>()
                .ok()?;
            let [x, y, width, height] = values.as_slice() else {
                return None;
            };
            Some(json!({"x":x,"y":y,"width":width,"height":height}))
        })
        .collect())
}
pub fn snapshot(p: &Value) -> Result<Vec<Value>> {
    let limit = p["max_nodes"].as_u64().unwrap_or(700).min(5000);
    let text = script(
        r#"on run argv
 set output to ""
 set n to item 1 of argv as integer
 tell application "System Events" to tell first application process whose frontmost is true
  repeat with elem in (entire contents of front window)
   if n is 0 then exit repeat
   set n to n - 1
   try
    set {x1,y1} to position of elem
    set {w,h} to size of elem
    set labelText to name of elem
    if labelText is missing value then set labelText to description of elem
    set output to output & role of elem & tab & x1 & tab & y1 & tab & w & tab & h & tab & labelText & linefeed
   end try
  end repeat
 end tell
 return output
end run"#,
        &[&limit.to_string()],
    )?;
    let pid = active()?["pid"].clone();
    Ok(text.lines().filter_map(|line|{
 let v:Vec<_>=line.splitn(6,'\t').collect();if v.len()!=6{return None}
 let nums=v[1..5].iter().map(|n|n.parse::<i32>().ok()).collect::<Option<Vec<_>>>()?;
 Some(json!({"source":"accessibility","pid":pid,"role":v[0],"name":v[5],"bounds":{"x":nums[0],"y":nums[1],"width":nums[2],"height":nums[3]}}))
 }).collect())
}
