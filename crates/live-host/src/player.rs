//! WebView2 composition hosting for the live wallpaper player page.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
    ICoreWebView2CompositionController, ICoreWebView2Controller, ICoreWebView2Environment3,
    ICoreWebView2EnvironmentOptions, ICoreWebView2Settings, ICoreWebView2_3,
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Interface, IUnknown, PCWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};

const EMBEDDED_PLAYER_HTML: &str = include_str!("player.html");

/// Live WebView2 state. The fields are kept alive for the whole process.
pub struct Player {
    controller: ICoreWebView2Controller,
    device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _composition_controller: ICoreWebView2CompositionController,
}

/// Create the environment, composition controller, DComp tree and navigate.
pub fn initialize(hwnd: HWND, video: &Path) -> Result<Player, String> {
    unsafe { initialize_inner(hwnd, video) }
}

unsafe fn initialize_inner(hwnd: HWND, video: &Path) -> Result<Player, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let root = PathBuf::from(local_app_data).join("Wallpaper Studio");
    let user_data_dir = root.join("live-webview");
    let host_dir = root.join("live-host");

    fs::create_dir_all(&user_data_dir).map_err(|e| format!("create user data dir: {e}"))?;
    fs::create_dir_all(&host_dir).map_err(|e| format!("create live-host dir: {e}"))?;
    let html_path = host_dir.join("player.html");
    fs::write(&html_path, EMBEDDED_PLAYER_HTML).map_err(|e| format!("write player.html: {e}"))?;

    let video = fs::canonicalize(video).map_err(|e| format!("resolve video path: {e}"))?;
    let media_dir = video
        .parent()
        .ok_or("video path has no parent directory")?
        .to_path_buf();
    let file_name = video
        .file_name()
        .ok_or("video path has no file name")?
        .to_string_lossy()
        .into_owned();

    // The bindings expose no IsAutoplayAllowed setter, so autoplay is enabled
    // with the Chromium switch below (plus muted autoplay in player.html).
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_additional_browser_arguments(
        "--autoplay-policy=no-user-gesture-required".to_string(),
    );
    let options_interface: ICoreWebView2EnvironmentOptions = options.into();
    let user_data_wide = wide(user_data_dir.to_string_lossy().as_ref());

    let environment = {
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    PCWSTR(user_data_wide.as_ptr()),
                    Some(&options_interface),
                    &handler,
                )
                .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |result, environment| {
                result?;
                tx.send(environment.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                    .map_err(|_| windows::core::Error::from(E_POINTER))?;
                Ok(())
            }),
        )
        .map_err(|e| format!("create WebView2 environment: {e}"))?;
        rx.recv()
            .map_err(|_| "create WebView2 environment: channel closed".to_string())?
            .map_err(|e| format!("create WebView2 environment: {e}"))?
    };

    let env3 = environment
        .cast::<ICoreWebView2Environment3>()
        .map_err(|e| format!("cast environment to ICoreWebView2Environment3: {e}"))?;
    let composition_controller = {
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2CompositionControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                env3.CreateCoreWebView2CompositionController(hwnd, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |result, controller| {
                result?;
                tx.send(controller.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                    .map_err(|_| windows::core::Error::from(E_POINTER))?;
                Ok(())
            }),
        )
        .map_err(|e| format!("create composition controller: {e}"))?;
        rx.recv()
            .map_err(|_| "create composition controller: channel closed".to_string())?
            .map_err(|e| format!("create composition controller: {e}"))?
    };

    // DComp device -> target for our HWND -> root visual -> WebView visual.
    let device: IDCompositionDevice = unsafe { DCompositionCreateDevice2(None::<&IUnknown>) }
        .map_err(|e| format!("DCompositionCreateDevice2: {e}"))?;
    let target = unsafe { device.CreateTargetForHwnd(hwnd, true) }
        .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
    let root_visual = unsafe { device.CreateVisual() }
        .map_err(|e| format!("CreateVisual: {e}"))?;
    unsafe { target.SetRoot(&root_visual) }.map_err(|e| format!("SetRoot: {e}"))?;

    // A composition controller also implements ICoreWebView2Controller; that is
    // where Bounds / CoreWebView2 live. SetBounds sizes the visual too.
    let controller = composition_controller
        .cast::<ICoreWebView2Controller>()
        .map_err(|e| format!("cast to ICoreWebView2Controller: {e}"))?;
    unsafe {
        controller
            .SetBounds(RECT {
                left: 0,
                top: 0,
                right: 960,
                bottom: 540,
            })
            .map_err(|e| format!("SetBounds: {e}"))?;
        composition_controller
            .SetRootVisualTarget(&root_visual)
            .map_err(|e| format!("SetRootVisualTarget: {e}"))?;
        device.Commit().map_err(|e| format!("Commit: {e}"))?;
    }

    let webview = unsafe { controller.CoreWebView2() }
        .map_err(|e| format!("CoreWebView2: {e}"))?;
    let webview3 = webview
        .cast::<ICoreWebView2_3>()
        .map_err(|e| format!("cast webview to ICoreWebView2_3: {e}"))?;

    let wallpaper_host = wide("wallpaper.local");
    let media_host = wide("media.local");
    let host_dir_wide = wide(host_dir.to_string_lossy().as_ref());
    let media_dir_wide = wide(media_dir.to_string_lossy().as_ref());
    unsafe {
        webview3
            .SetVirtualHostNameToFolderMapping(
                PCWSTR(wallpaper_host.as_ptr()),
                PCWSTR(host_dir_wide.as_ptr()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
            )
            .map_err(|e| format!("map wallpaper.local: {e}"))?;
        webview3
            .SetVirtualHostNameToFolderMapping(
                PCWSTR(media_host.as_ptr()),
                PCWSTR(media_dir_wide.as_ptr()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
            )
            .map_err(|e| format!("map media.local: {e}"))?;
    }

    let settings: ICoreWebView2Settings =
        unsafe { webview.Settings() }.map_err(|e| format!("Settings: {e}"))?;
    settings
        .SetAreDefaultContextMenusEnabled(false)
        .map_err(|e| format!("disable context menu: {e}"))?;
    settings
        .SetAreDevToolsEnabled(false)
        .map_err(|e| format!("disable devtools: {e}"))?;
    settings
        .SetIsStatusBarEnabled(false)
        .map_err(|e| format!("disable status bar: {e}"))?;
    settings
        .SetIsZoomControlEnabled(false)
        .map_err(|e| format!("disable zoom: {e}"))?;

    let url = format!(
        "https://wallpaper.local/player.html?file={}",
        url_encode(&file_name)
    );
    let url_wide = wide(&url);
    unsafe { webview.Navigate(PCWSTR(url_wide.as_ptr())) }
        .map_err(|e| format!("Navigate: {e}"))?;

    Ok(Player {
        controller,
        device,
        _target: target,
        _composition_controller: composition_controller,
    })
}

/// Match the WebView bounds and the DComp visual to the host window.
pub fn resize(player: &Player, bounds: RECT) -> Result<(), String> {
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    unsafe {
        player
            .controller
            .SetBounds(RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            })
            .map_err(|e| format!("SetBounds: {e}"))?;
        player.device.Commit().map_err(|e| format!("Commit: {e}"))?;
    }
    Ok(())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
