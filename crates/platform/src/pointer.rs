//! Identify the actual pointer recipient, including background windows.
use super::*;
#[cfg(windows)]
pub fn owner(x: i32, y: i32) -> Result<u32> {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetWindowThreadProcessId, WindowFromPoint,
        },
    };
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(
            GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT),
            &mut pid,
        );
    }
    ensure!(pid != 0, "Unknown pointer recipient");
    Ok(pid)
}

#[cfg(target_os = "macos")]
pub fn owner(x: i32, y: i32) -> Result<u32> {
    use std::ffi::c_void;
    type Ref = *const c_void;
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateSystemWide() -> Ref;
        fn AXUIElementCopyElementAtPosition(app: Ref, x: f32, y: f32, out: *mut Ref) -> i32;
        fn AXUIElementGetPid(el: Ref, pid: *mut i32) -> i32;
        fn CFRelease(el: Ref);
    }
    let mut pid = 0;
    unsafe {
        let system = AXUIElementCreateSystemWide();
        ensure!(!system.is_null(), "Accessibility unavailable");
        let mut element = std::ptr::null();
        let status = AXUIElementCopyElementAtPosition(system, x as f32, y as f32, &mut element);
        CFRelease(system);
        ensure!(status == 0 && !element.is_null(), "No accessibility target");
        let status = AXUIElementGetPid(element, &mut pid);
        CFRelease(element);
        ensure!(status == 0 && pid > 0, "Unknown pointer recipient");
    }
    Ok(pid as u32)
}

#[cfg(target_os = "linux")]
pub fn owner(x: i32, y: i32) -> Result<u32> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt},
    };
    ensure!(
        !super::linux::wayland(),
        "Pointer verification requires an X11 desktop"
    );
    let (conn, index) = x11rb::connect(None)?;
    let root = conn.setup().roots[index].root;
    let atom = conn.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    let mut window = root;
    let mut pid = None;
    for _ in 0..32 {
        let hit = conn
            .translate_coordinates(root, window, x.try_into()?, y.try_into()?)?
            .reply()?;
        if hit.child == 0 {
            break;
        }
        window = hit.child;
        let prop = conn
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;
        if let Some(id) = prop.value32().and_then(|mut v| v.next()) {
            pid = Some(id);
        }
    }
    pid.context("Cannot verify the X11 pointer target")
}
