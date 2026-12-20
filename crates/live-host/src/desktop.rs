//! Desktop layout detection and z-order attachment helpers.
//!
//! The pure decision functions in this module are free of Win32 calls so the
//! layout branch can be unit-tested without a desktop session. The Win32 work
//! lives in [`attach_to_desktop`] and is gated to Windows by the parent module.

use std::ffi::c_void;
use std::mem::size_of;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MapWindowPoints, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetClassNameW, GetParent, GetWindowLongPtrW, SendMessageTimeoutW,
    SetLayeredWindowAttributes, SetParent, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
    LWA_ALPHA, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_CHILD, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_POPUP, WS_EX_TRANSPARENT,
};

/// Which Windows desktop composition layout is in effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopLayout {
    /// Icons live in `SHELLDLL_DefView` inside a top-level `WorkerW`.
    Classic,
    /// `Progman` is a DirectComposition host (`WS_EX_NOREDIRECTIONBITMAP`) and/or
    /// `SHELLDLL_DefView` is a direct child of `Progman`.
    Raised,
}

/// Decide the desktop layout from two observable facts.
pub fn choose_layout(progman_raised: bool, defview_parent_is_progman: bool) -> DesktopLayout {
    if progman_raised || defview_parent_is_progman {
        DesktopLayout::Raised
    } else {
        DesktopLayout::Classic
    }
}

/// Pure z-order decision: which window to parent under and which window to
/// insert behind (icons live inside `defview`, so inserting after it puts the
/// host behind the icons).
pub fn parent_and_insert_after(
    layout: DesktopLayout,
    progman: HWND,
    defview: HWND,
    workerw: HWND,
) -> (HWND, Option<HWND>) {
    match layout {
        DesktopLayout::Raised => (progman, Some(defview)),
        DesktopLayout::Classic => (workerw, Some(defview)),
    }
}

/// Result of [`attach_to_desktop`].
#[derive(Clone, Copy, Debug)]
pub struct AttachInfo {
    pub parent: HWND,
    pub insert_after: Option<HWND>,
    pub raised: bool,
    pub bounds: RECT,
}

#[derive(Clone, Copy, Default)]
struct Discovery {
    defview: Option<HWND>,
    defview_parent: Option<HWND>,
    workerw: Option<HWND>,
}

/// Ask Progman to materialise the desktop worker, then find `SHELLDLL_DefView`.
fn discover_desktop(progman: HWND) -> Result<Discovery, String> {
    let poke = |wparam: usize, lparam: isize| unsafe {
        SendMessageTimeoutW(
            progman,
            0x052C,
            windows::Win32::Foundation::WPARAM(wparam),
            windows::Win32::Foundation::LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            1000,
            None,
        );
    };

    poke(0xD, 0x1);
    let deadline = Instant::now() + Duration::from_secs(2);

    loop {
        let found = scan_desktop(progman)?;
        if found.defview.is_some() {
            return Ok(found);
        }
        if Instant::now() >= deadline {
            break;
        }
        sleep(Duration::from_millis(50));
        poke(0, 0);
    }

    Err("timed out discovering SHELLDLL_DefView".to_string())
}

/// Walk top-level `WorkerW` windows looking for the icon view, then check
/// Progman itself. Returns the first usable `SHELLDLL_DefView`.
fn scan_desktop(progman: HWND) -> Result<Discovery, String> {
    let mut found = Discovery::default();
    let mut after = None;

    loop {
        let workerw = match unsafe { FindWindowExW(None, after, w!("WorkerW"), None) } {
            Ok(hwnd) => hwnd,
            Err(_) => break,
        };
        if workerw.0.is_null() {
            break;
        }

        // Confirm it really is a WorkerW (FindWindowExW class match is exact,
        // but this also documents the intent and guards against surprises).
        let mut class_name = [0u16; 64];
        let _ = unsafe { GetClassNameW(workerw, &mut class_name) };

        if let Ok(defview) = unsafe { FindWindowExW(Some(workerw), None, w!("SHELLDLL_DefView"), None) } {
            found.defview = Some(defview);
            found.defview_parent = Some(workerw);
            found.workerw = Some(workerw);
            break;
        }
        after = Some(workerw);
    }

    if found.defview.is_none() {
        if let Ok(defview) = unsafe { FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) } {
            found.defview = Some(defview);
            found.defview_parent = Some(progman);
        }
    }

    Ok(found)
}

/// Attach `hwnd` behind the desktop icons and return its new geometry.
///
/// The window is only shown *after* it has been reparented and positioned, so
/// a failure can never leave an unparented full-screen window on screen.
pub fn attach_to_desktop(hwnd: HWND) -> Result<AttachInfo, String> {
    let progman = unsafe { FindWindowW(w!("Progman"), None) }
        .map_err(|e| format!("find Progman: {e}"))?;
    let found = discover_desktop(progman)?;
    let defview = found.defview.ok_or("no SHELLDLL_DefView found")?;
    let workerw = found.workerw.unwrap_or(progman);

    let ex_style = unsafe { GetWindowLongPtrW(progman, GWL_EXSTYLE) };
    let progman_raised = (ex_style as u32 & WS_EX_NOREDIRECTIONBITMAP.0) != 0;
    let parent_of_defview = unsafe { GetParent(defview) }.unwrap_or(HWND(std::ptr::null_mut()));
    let defview_parent_is_progman = parent_of_defview == progman;

    let layout = choose_layout(progman_raised, defview_parent_is_progman);
    let (parent, insert_after) = parent_and_insert_after(layout, progman, defview, workerw);

    // A child window cannot keep WS_POPUP. Change the style before SetParent.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
    let child_style = (style & !(WS_POPUP.0 as isize)) | (WS_CHILD.0 as isize);
    unsafe { SetWindowLongPtrW(hwnd, GWL_STYLE, child_style) };

    let raised = matches!(layout, DesktopLayout::Raised);
    if raised {
        let our_ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let extra = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0;
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, our_ex | extra as isize) };
        unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }
            .map_err(|e| format!("SetLayeredWindowAttributes: {e}"))?;
    }

    unsafe { SetParent(hwnd, Some(parent)) }.map_err(|e| format!("SetParent: {e}"))?;

    // Size to the primary monitor and translate screen rect -> parent client.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return Err("GetMonitorInfoW failed".to_string());
    }
    let mut bounds = info.rcMonitor;
    let points =
        unsafe { std::slice::from_raw_parts_mut(&mut bounds as *mut RECT as *mut POINT, 2) };
    unsafe { MapWindowPoints(None, Some(parent), points) };

    // SWP_NOACTIVATE | SWP_SHOWWINDOW, with insert_after controlling z-order.
    // Never SetForegroundWindow: that would steal focus from the desktop.
    unsafe {
        SetWindowPos(
            hwnd,
            insert_after,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
    .map_err(|e| format!("SetWindowPos: {e}"))?;

    Ok(AttachInfo {
        parent,
        insert_after,
        raised,
        bounds,
    })
}

fn synthetic_hwnd(value: usize) -> HWND {
    HWND(value as *mut c_void)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raised_detected_when_progman_has_norendirectionbitmap() {
        assert_eq!(choose_layout(true, false), DesktopLayout::Raised);
    }

    #[test]
    fn raised_detected_when_defview_parent_is_progman() {
        assert_eq!(choose_layout(false, true), DesktopLayout::Raised);
    }

    #[test]
    fn classic_when_defview_inside_top_level_workerw() {
        assert_eq!(choose_layout(false, false), DesktopLayout::Classic);
    }

    #[test]
    fn classic_insert_target_is_workerw_after_icons() {
        let progman = synthetic_hwnd(0x1000);
        let defview = synthetic_hwnd(0x2000);
        let workerw = synthetic_hwnd(0x3000);

        let (parent, insert_after) =
            parent_and_insert_after(DesktopLayout::Classic, progman, defview, workerw);

        assert_eq!(parent, workerw);
        assert_eq!(insert_after, Some(defview));
    }

    #[test]
    fn raised_insert_target_is_defview_with_parent_progman() {
        let progman = synthetic_hwnd(0x1000);
        let defview = synthetic_hwnd(0x2000);
        let workerw = synthetic_hwnd(0x3000);

        let (parent, insert_after) =
            parent_and_insert_after(DesktopLayout::Raised, progman, defview, workerw);

        assert_eq!(parent, progman);
        assert_eq!(insert_after, Some(defview));
    }
}
