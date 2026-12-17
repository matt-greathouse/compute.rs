use super::*;
use uiautomation::{UIAutomation, UIElement, UITreeWalker};
use windows_sys::Win32::{
    Foundation::HWND, System::StationsAndDesktops::*, UI::WindowsAndMessaging::*,
};

pub fn permissions(_: bool) -> Result<Value> {
    Ok(json!({"accessibility":UIAutomation::new().is_ok(),"screen_capture":primary().is_ok()}))
}
pub fn open_permissions(_: &str) -> Result<Value> {
    Command::new("explorer.exe")
        .arg("ms-settings:privacy")
        .spawn()?;
    Ok(json!({"opened":true}))
}
pub fn session_state() -> Result<Value> {
    // Inspect the input desktop without changing the active desktop.
    let ready = unsafe {
        let h = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if h.is_null() {
            false
        } else {
            let mut name = [0u16; 256];
            let mut size = 0;
            let read =
                GetUserObjectInformationW(h, UOI_NAME, name.as_mut_ptr().cast(), 512, &mut size);
            let accessible = read != 0
                && String::from_utf16_lossy(&name)
                    .trim_end_matches('\0')
                    .eq_ignore_ascii_case("default");
            CloseDesktop(h);
            accessible
        }
    };
    Ok(
        json!({"detection_supported":true,"ready":ready,"screen_locked":!ready,"status":if ready{"ready"}else{"locked"}}),
    )
}
pub fn wake() -> Result<Value> {
    ensure!(session_state()?["ready"] == true, "desktop locked");
    // Send a display power request without clicking or typing.
    unsafe {
        PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, -1);
    }
    session_state()
}
pub fn window(op: &str, id: &str, p: &Value) -> Result<Value> {
    let h = id.parse::<usize>()? as HWND;
    // Validate the externally supplied HWND before each operation.
    let ok = unsafe {
        ensure!(
            !h.is_null() && IsWindow(h) != 0 && IsWindowVisible(h) != 0,
            "invalid window"
        );
        match op {
            "window.close" => PostMessageW(h, WM_CLOSE, 0, 0),
            "window.bounds" => {
                let (w, hgt) = point(p, "width", "height")?;
                ensure!(w > 0 && hgt > 0, "invalid dimensions");
                SetWindowPos(
                    h,
                    std::ptr::null_mut(),
                    integer(p, "x")?,
                    integer(p, "y")?,
                    w,
                    hgt,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            _ => {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                }
                SetForegroundWindow(h)
            }
        }
    };
    ensure!(ok != 0, "window operation denied");
    Ok(json!({"id":id}))
}
fn normalize(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .trim_end_matches(".exe")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn find_app<'a>(rows: &'a [Value], query: &str) -> Result<&'a Value> {
    let name = normalize(query);
    ensure!(!name.is_empty(), "missing application name");
    let mut candidates = Vec::new();
    let mut exact = Vec::new();
    for row in rows {
        let label = normalize(row["Name"].as_str().unwrap_or_default());
        let id = row["AppID"].as_str().unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        if label == name
            || id.eq_ignore_ascii_case(query)
            || id
                .rsplit('\\')
                .next()
                .is_some_and(|s| s.to_ascii_lowercase().ends_with(".exe") && normalize(s) == name)
        {
            exact.push(row)
        } else if label.starts_with(&name) {
            candidates.push(row)
        }
    }
    let matches = if exact.is_empty() { candidates } else { exact };
    ensure!(!matches.is_empty(), "application not found in Start");
    ensure!(
        matches.len() == 1,
        "ambiguous application name, specify the full name"
    );
    Ok(matches[0])
}

pub fn launch(query: &str) -> Result<Value> {
    use std::os::windows::process::CommandExt;
    match Command::new(query).spawn() {
        Ok(child) => return Ok(json!({"pid":child.id(),"name":query})),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("cannot launch {query}")),
    }
    // The lookup is constant. User input is compared with the returned catalog in Rust.
    let system = PathBuf::from(std::env::var_os("SystemRoot").context("missing SystemRoot")?);
    let catalog=Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .creation_flags(0x08000000)
        .args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding=[Text.Encoding]::UTF8; ConvertTo-Json -Compress -InputObject @(Get-StartApps | Select-Object Name,AppID)"])
        .output()?;
    ensure!(catalog.status.success(), "cannot read Start catalog");
    let apps: Vec<Value> = serde_json::from_slice(&catalog.stdout)?;
    let app = find_app(&apps, query)?;
    let id = field(app, "AppID")?;
    Command::new(system.join("explorer.exe"))
        .arg(format!(r"shell:AppsFolder\{id}"))
        .spawn()?;
    Ok(json!({"name":app["Name"],"app_id":id}))
}

#[test]
fn catalog_lookup() {
    let rows = [
        json!({"Name":"Calculator","AppID":"Example.Calculator!App"}),
        json!({"Name":"Calculator Preview","AppID":"Example.Preview!App"}),
        json!({"Name":"Visual Studio Code","AppID":r"C:\Apps\Code.exe"}),
    ];
    assert!(find_app(&rows, "calc").is_err());
    assert_eq!(find_app(&rows, "calculator").unwrap(), &rows[0]);
    assert_eq!(find_app(&rows, "example.preview!app").unwrap(), &rows[1]);
    for q in ["code.exe", "Visual-Studio Code.exe"] {
        assert_eq!(find_app(&rows, q).unwrap(), &rows[2])
    }
}
fn describe(e: &UIElement) -> Value {
    let bounds = e.get_bounding_rectangle().ok().map(
        |r| json!({"x":r.get_left(),"y":r.get_top(),"width":r.get_width(),"height":r.get_height()}),
    );
    let role = e
        .get_control_type()
        .map(|c| format!("{c:?}"))
        .unwrap_or_default();
    json!({"role":role,"name":e.get_name().unwrap_or_default(),"pid":e.get_process_id().ok(),"bounds":bounds,"enabled":e.is_enabled().unwrap_or(false),"accepts_text_input":role=="Edit","available":true,"source":"uia"})
}
pub fn focused() -> Result<Value> {
    Ok(describe(&UIAutomation::new()?.get_focused_element()?))
}
// Zen exposes the floating address field as a Gecko combo box named
// "Search...". Verify its browser toolbar ancestry instead of that label.
pub fn zen_address_focused() -> Result<bool> {
    use uiautomation::types::ControlType;
    let api = UIAutomation::new()?;
    let mut element = api.get_focused_element()?;
    if element.get_automation_id()? != "urlbar-input"
        || element.get_framework_id()? != "Gecko"
        || !matches!(
            element.get_control_type()?,
            ControlType::ComboBox | ControlType::Edit
        )
    {
        return Ok(false);
    }
    let tree = api.get_control_view_walker()?;
    let hwnd = unsafe { GetForegroundWindow() };
    ensure!(!hwnd.is_null(), "No foreground window");
    let root = api.element_from_handle((hwnd as isize).into())?;
    let mut toolbar = false;
    for _ in 0..16 {
        element = tree.get_parent(&element)?;
        if api.compare_elements(&element, &root)? {
            return Ok(toolbar);
        }
        match element.get_control_type()? {
            ControlType::Document => return Ok(false),
            ControlType::ToolBar if element.get_automation_id()? == "nav-bar" => toolbar = true,
            _ => {}
        }
    }
    Ok(false)
}
pub fn snapshot(p: &Value) -> Result<Vec<Value>> {
    fn walk(
        tree: &UITreeWalker,
        e: &UIElement,
        depth: u64,
        budget: &mut u64,
        interactive: bool,
        documents: bool,
        out: &mut Vec<Value>,
    ) {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        if documents
            && e.get_control_type()
                .is_ok_and(|role| role == uiautomation::types::ControlType::Document)
        {
            if !e.is_offscreen().unwrap_or(true) {
                out.push(describe(e))
            }
            return;
        }
        if !documents
            && !e.is_offscreen().unwrap_or(false)
            && (!interactive || e.is_keyboard_focusable().unwrap_or(false))
        {
            out.push(describe(e))
        }
        if depth == 0 {
            return;
        }
        let mut child = tree.get_first_child(e);
        while let Ok(node) = child {
            walk(tree, &node, depth - 1, budget, interactive, documents, out);
            if *budget == 0 {
                break;
            }
            child = tree.get_next_sibling(&node);
        }
    }
    let api = UIAutomation::new()?;
    let hwnd = unsafe { GetForegroundWindow() };
    ensure!(!hwnd.is_null(), "no foreground window");
    let root = api.element_from_handle((hwnd as isize).into())?;
    let mut out = vec![];
    let mut budget = p["max_nodes"].as_u64().unwrap_or(700).min(5000);
    walk(
        &api.get_control_view_walker()?,
        &root,
        p["max_depth"].as_u64().unwrap_or(8).min(32),
        &mut budget,
        p["interactive_only"] == true,
        p["documents_only"] == true,
        &mut out,
    );
    Ok(out)
}
