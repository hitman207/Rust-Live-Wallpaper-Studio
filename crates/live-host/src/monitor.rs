//! System state polling used by the live host pause policy.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{
    CloseHandle, E_INVALIDARG, HANDLE, HWND, RECT, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_CONTROL_FLAGS,
    DESKTOP_READOBJECTS, UOI_NAME,
};
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemState {
    pub fullscreen: bool,
    pub on_battery: bool,
    pub session_locked: bool,
    pub parent_exited: bool,
}

pub struct SystemMonitor {
    parent: Option<HANDLE>,
    parent_exited: bool,
}

impl SystemMonitor {
    pub fn new(parent_pid: Option<u32>) -> Self {
        let mut parent_exited = false;
        let parent = match parent_pid {
            Some(pid) => match unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    false,
                    pid,
                )
            } {
                Ok(handle) => Some(handle),
                Err(error) if error.code() == E_INVALIDARG => {
                    parent_exited = true;
                    None
                }
                Err(error) => {
                    eprintln!(
                        "wallpaper-live-host: cannot monitor parent process {pid}: {error}"
                    );
                    None
                }
            },
            None => None,
        };
        Self {
            parent,
            parent_exited,
        }
    }

    pub fn poll(&mut self, own_hwnd: HWND) -> SystemState {
        SystemState {
            fullscreen: foreground_is_fullscreen(own_hwnd),
            on_battery: system_on_battery(),
            session_locked: session_is_locked(),
            parent_exited: self.parent_exited(),
        }
    }

    fn parent_exited(&mut self) -> bool {
        if !self.parent_exited {
            if let Some(handle) = self.parent {
                if unsafe { WaitForSingleObject(handle, 0) } == WAIT_OBJECT_0 {
                    self.parent_exited = true;
                }
            }
        }
        self.parent_exited
    }
}

impl Drop for SystemMonitor {
    fn drop(&mut self) {
        if let Some(handle) = self.parent {
            if !handle.is_invalid() {
                let _ = unsafe { CloseHandle(handle) };
            }
        }
    }
}

pub fn is_fullscreen_rect(window: RECT, monitor: RECT) -> bool {
    window.right > window.left
        && window.bottom > window.top
        && window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

fn is_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "SHELLDLL_DefView" | "SysListView32"
    )
}

pub fn should_ignore_foreground(foreground: HWND, own: HWND, class_name: &str) -> bool {
    foreground.is_invalid() || foreground == own || is_shell_class(class_name)
}

pub fn fullscreen_decision(
    foreground: HWND,
    own: HWND,
    class_name: &str,
    window_rect: RECT,
    monitor_rect: RECT,
) -> bool {
    !should_ignore_foreground(foreground, own, class_name)
        && is_fullscreen_rect(window_rect, monitor_rect)
}

pub fn is_on_battery(ac_line_status: u8) -> bool {
    ac_line_status == 0
}

pub fn desktop_name_is_locked(name: &str) -> bool {
    !name
        .trim_end_matches('\0')
        .eq_ignore_ascii_case("Default")
}

fn foreground_is_fullscreen(own_hwnd: HWND) -> bool {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() {
            return false;
        }
        let mut class_buffer = [0u16; 128];
        let class_len = GetClassNameW(foreground, &mut class_buffer);
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buffer[..class_len as usize])
        } else {
            String::new()
        };
        let mut window_rect = RECT::default();
        if GetWindowRect(foreground, &mut window_rect).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        fullscreen_decision(
            foreground,
            own_hwnd,
            &class_name,
            window_rect,
            info.rcMonitor,
        )
    }
}

fn system_on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return false;
    }
    is_on_battery(status.ACLineStatus)
}

fn session_is_locked() -> bool {
    unsafe {
        let desktop = match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => desktop,
            Err(_) => return true,
        };
        let mut name = [0u16; 128];
        let result = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr() as *mut c_void),
            (name.len() * size_of::<u16>()) as u32,
            None,
        );
        let _ = CloseDesktop(desktop);
        if result.is_err() {
            return true;
        }
        let len = name
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(name.len());
        let desktop_name = String::from_utf16_lossy(&name[..len]);
        desktop_name_is_locked(&desktop_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    fn hwnd(value: usize) -> HWND {
        HWND(value as *mut c_void)
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn fullscreen_rect_matches_equal_monitor() {
        assert!(is_fullscreen_rect(
            rect(0, 0, 1920, 1080),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_rect_allows_border_overscan() {
        assert!(is_fullscreen_rect(
            rect(-8, -8, 1928, 1088),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_rect_rejects_window_stopping_at_taskbar() {
        assert!(!is_fullscreen_rect(
            rect(0, 0, 1920, 1032),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_rect_rejects_window_on_other_monitor() {
        assert!(!is_fullscreen_rect(
            rect(1920, 0, 3840, 1080),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_rect_rejects_empty_rect() {
        assert!(!is_fullscreen_rect(
            rect(0, 0, 0, 0),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_decision_ignores_own_window() {
        let own = hwnd(0x1000);
        assert!(!fullscreen_decision(
            own,
            own,
            "WallpaperStudioLiveHost",
            rect(0, 0, 1920, 1080),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn fullscreen_decision_ignores_shell_windows() {
        for class_name in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "SHELLDLL_DefView",
            "SysListView32",
        ] {
            assert!(!fullscreen_decision(
                hwnd(0x2000),
                hwnd(0x1000),
                class_name,
                rect(0, 0, 1920, 1080),
                rect(0, 0, 1920, 1080)
            ));
        }
    }

    #[test]
    fn fullscreen_decision_accepts_covering_foreground_app() {
        assert!(fullscreen_decision(
            hwnd(0x2000),
            hwnd(0x1000),
            "Chrome_WidgetWin_1",
            rect(0, 0, 1920, 1080),
            rect(0, 0, 1920, 1080)
        ));
    }

    #[test]
    fn on_battery_only_when_ac_line_is_offline() {
        assert!(is_on_battery(0));
        assert!(!is_on_battery(1));
        assert!(!is_on_battery(255));
    }

    #[test]
    fn locked_desktop_is_any_non_default_input_desktop() {
        assert!(!desktop_name_is_locked("Default"));
        assert!(!desktop_name_is_locked("default"));
        assert!(desktop_name_is_locked("Winlogon"));
        assert!(!desktop_name_is_locked("Default\0"));
        assert!(desktop_name_is_locked(""));
    }

    #[test]
    fn nonexistent_parent_is_already_exited() {
        let monitor = SystemMonitor::new(Some(0));
        assert!(monitor.parent_exited);
        assert!(monitor.parent.is_none());
    }

    #[test]
    fn no_parent_pid_does_not_exit() {
        let monitor = SystemMonitor::new(None);
        assert!(!monitor.parent_exited);
        assert!(monitor.parent.is_none());
    }

    #[test]
    fn system_state_default_is_unpaused() {
        let state = SystemState::default();
        assert_eq!(
            state,
            SystemState {
                fullscreen: false,
                on_battery: false,
                session_locked: false,
                parent_exited: false,
            }
        );
    }
}
