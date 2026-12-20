//! Standalone WebView2 live-wallpaper host.
//!
//! `wallpaper-live-host.exe --file <video> [--windowed]`

mod ipc;
mod policy;

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod player;

#[cfg(not(windows))]
fn main() {
    eprintln!("wallpaper-live-host is Windows-only");
}

#[cfg(windows)]
fn main() {
    if let Err(error) = run() {
        eprintln!("wallpaper-live-host: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
use clap::Parser;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, PostQuitMessage, WM_DESTROY};

#[cfg(windows)]
#[derive(Parser)]
#[command(name = "wallpaper-live-host", about = "Render a looping video behind desktop icons")]
struct Args {
    /// Path to the video file to loop.
    #[arg(long, value_name = "VIDEO")]
    file: std::path::PathBuf,

    /// Show a normal 960x540 window instead of attaching to the desktop.
    #[arg(long)]
    windowed: bool,
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, GetSystemMetrics, RegisterClassW,
        SetWindowPos, ShowWindow, TranslateMessage, MSG, WNDCLASSW, SM_CXSCREEN, SM_CYSCREEN,
        SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_OVERLAPPEDWINDOW, WS_POPUP,
    };
    use windows::core::w;

    let args = Args::parse();

    // Per-monitor DPI awareness must be set before any window is created.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| format!("CoInitializeEx: {e}"))?;

    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| format!("GetModuleHandleW: {e}"))?;
    let class_name = w!("WallpaperStudioLiveHost");
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err(format!(
            "RegisterClassW failed: {}",
            unsafe { windows::Win32::Foundation::GetLastError() }.0
        ));
    }

    let style = if args.windowed {
        WS_OVERLAPPEDWINDOW
    } else {
        WS_POPUP
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Wallpaper Studio Live Host"),
            style,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
    .map_err(|e| format!("CreateWindowExW: {e}"))?;

    let active_player = player::initialize(hwnd, &args.file)?;

    if args.windowed {
        let width = 960;
        let height = 540;
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let x = (screen_width - width) / 2;
        let y = (screen_height - height) / 2;
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .map_err(|e| format!("SetWindowPos (windowed): {e}"))?;
        player::resize(
            &active_player,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
        )?;
        unsafe { ShowWindow(hwnd, SW_SHOW) };
    } else {
        let attached = desktop::attach_to_desktop(hwnd)?;
        // attach_to_desktop already sized and showed the window with
        // SWP_NOACTIVATE | SWP_SHOWWINDOW; mirror that size in WebView2/DComp.
        player::resize(&active_player, attached.bounds)?;
    }

    let mut message = MSG::default();
    loop {
        let status = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if status.0 == 0 {
            break;
        }
        if status.0 == -1 {
            return Err("GetMessageW failed".to_string());
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    Ok(())
}

#[cfg(windows)]
unsafe extern "system" fn wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    if message == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return windows::Win32::Foundation::LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
