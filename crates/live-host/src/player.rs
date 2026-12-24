//! WebView2 composition hosting for the live wallpaper player page.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, COREWEBVIEW2_COLOR,
    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, COREWEBVIEW2_WEB_ERROR_STATUS,
    ICoreWebView2, ICoreWebView2CompositionController,
    ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Environment3,
    ICoreWebView2EnvironmentOptions, ICoreWebView2Settings, ICoreWebView2_19, ICoreWebView2_3,
};
use webview2_com::{
    take_pwstr, CoTaskMemPWSTR, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler,
    NavigationCompletedEventHandler, WebMessageReceivedEventHandler,
};
use windows::core::{Interface, IUnknown, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};

const EMBEDDED_PLAYER_HTML: &str = include_str!("player.html");

/// Live WebView2 state. The fields are kept alive for the whole process.
pub struct Player {
    controller: ICoreWebView2Controller,
    _device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _root_visual: IDCompositionVisual,
    _webview_visual: IDCompositionVisual,
    _composition_controller: ICoreWebView2CompositionController,
    paused: Arc<AtomicBool>,
    playback: Arc<Mutex<PlaybackTracker>>,
}

/// Snapshot of the player page's reported readiness and failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackStatus {
    ready: bool,
    playing: bool,
    error: Option<String>,
    last_progress_at: Option<Instant>,
}

impl PlaybackStatus {
    /// Report `Playing` only once video playback has started, or once a frame
    /// is loaded while media is policy-paused from startup (for example a
    /// locked session).
    pub fn can_report_playing(&self, media_paused: bool) -> bool {
        self.playing || (self.ready && media_paused)
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn stalled_for(&self, now: Instant, timeout: Duration) -> bool {
        self.error.is_none()
            && self.playing
            && self
                .last_progress_at
                .is_some_and(|t| now.saturating_duration_since(t) >= timeout)
    }

    pub fn last_progress_at(&self) -> Option<Instant> {
        self.last_progress_at
    }
}

/// Accumulates diagnostics from WebView2 callbacks until the main loop polls.
#[derive(Default)]
pub struct PlaybackTracker {
    ready: bool,
    playing: bool,
    error: Option<String>,
    last_current_time: Option<f64>,
    last_progress_at: Option<Instant>,
}

impl PlaybackTracker {
    fn status(&self) -> PlaybackStatus {
        PlaybackStatus {
            ready: self.ready,
            playing: self.playing,
            error: self.error.clone(),
            last_progress_at: self.last_progress_at,
        }
    }

    fn reset_progress(&mut self, now: Instant) {
        self.last_current_time = None;
        self.last_progress_at = Some(now);
    }

    fn on_navigation(&mut self, ok: bool, status: i32) {
        if !ok && self.error.is_none() {
            self.playing = false;
            self.error = Some(format!(
                "player page failed to load (WebView2 error {status})"
            ));
        }
    }

    fn on_page_message(&mut self, json: &str) {
        self.on_page_message_at(json, Instant::now());
    }

    fn on_page_message_at(&mut self, json: &str, now: Instant) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
            return;
        };
        if value.get("paused").and_then(serde_json::Value::as_bool) == Some(false) {
            if let Some(t) = value
                .get("currentTime")
                .and_then(serde_json::Value::as_f64)
            {
                let advanced = self.last_progress_at.is_none()
                    || self
                        .last_current_time
                        .map_or(true, |prev| (t - prev).abs() > 1e-6);
                if advanced {
                    self.last_current_time = Some(t);
                    self.last_progress_at = Some(now);
                }
            }
        }
        match value.get("type").and_then(serde_json::Value::as_str) {
            Some("video-ready") => self.ready = true,
            Some("video-playing") => {
                self.ready = true;
                self.playing = true;
            }
            Some("video-error") => {
                if self.error.is_none() {
                    self.playing = false;
                    self.error = Some(video_error_message(&value));
                }
            }
            Some("play-rejected") => {
                let name = value
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let message = value
                    .get("message")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("unknown error");
                if name != "AbortError" && !message.contains("AbortError") && self.error.is_none()
                {
                    self.playing = false;
                    self.error = Some(format!(
                        "video playback could not start: {}",
                        clean_message(message)
                    ));
                }
            }
            _ => {}
        }
    }
}

impl Player {
    pub fn playback_status(&self) -> PlaybackStatus {
        self.playback
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .status()
    }
}

/// Restart the stall-detection grace window after an intentional reload/resume.
pub fn reset_progress(player: &Player, now: Instant) {
    player
        .playback
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .reset_progress(now);
}

/// Reload the embedded player page in place.
pub fn reload(player: &Player) -> Result<(), String> {
    let webview = unsafe { player.controller.CoreWebView2() }
        .map_err(|e| format!("reload player page: {e}"))?;
    unsafe { webview.Reload() }.map_err(|e| format!("reload player page: {e}"))
}

fn video_error_message(value: &serde_json::Value) -> String {
    let code = value
        .get("errorCode")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let base = match code {
        1 => "video playback was aborted",
        2 => "video network error",
        3 => "video could not be decoded",
        4 => "video format is not supported or the file is missing",
        _ => "video playback failed",
    };
    let detail = value
        .get("errorMessage")
        .and_then(serde_json::Value::as_str)
        .map(clean_message)
        .unwrap_or_default();
    if detail.is_empty() {
        base.to_string()
    } else {
        format!("{base}: {detail}")
    }
}

fn clean_message(text: &str) -> String {
    text.replace(['\r', '\n', '\t'], " ").trim().to_string()
}

/// Create the environment, composition controller, DComp tree and navigate.
pub fn initialize(hwnd: HWND, video: &Path, bounds: RECT) -> Result<Player, String> {
    unsafe { initialize_inner(hwnd, video, bounds) }
}

unsafe fn initialize_inner(hwnd: HWND, video: &Path, bounds: RECT) -> Result<Player, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let root = PathBuf::from(local_app_data).join("Wallpaper Studio");
    let user_data_dir = root.join("live-webview");
    let host_dir = root.join("live-host");

    fs::create_dir_all(&user_data_dir).map_err(|e| format!("create user data dir: {e}"))?;
    fs::create_dir_all(&host_dir).map_err(|e| format!("create live-host dir: {e}"))?;
    let html_path = host_dir.join("player.html");
    fs::write(&html_path, EMBEDDED_PLAYER_HTML).map_err(|e| format!("write player.html: {e}"))?;

    let video = strip_verbatim_prefix(
        fs::canonicalize(video).map_err(|e| format!("resolve video path: {e}"))?,
    );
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
    // Desktop-attached windows sit behind the shell and can be treated as
    // occluded/backgrounded; disable those throttles so rendering and video
    // playback continue while the window is not foreground.
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        options.set_additional_browser_arguments(
            "--autoplay-policy=no-user-gesture-required \
             --disable-features=CalculateNativeWinOcclusion \
             --disable-backgrounding-occluded-windows \
             --disable-renderer-backgrounding \
             --disable-background-timer-throttling"
                .to_string(),
        );
    }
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
    // WebView2 must receive a child visual, not the target's root visual.
    let device: IDCompositionDevice = unsafe { DCompositionCreateDevice2(None::<&IUnknown>) }
        .map_err(|e| format!("DCompositionCreateDevice2: {e}"))?;
    let target = unsafe { device.CreateTargetForHwnd(hwnd, true) }
        .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
    let root_visual = unsafe { device.CreateVisual() }
        .map_err(|e| format!("CreateVisual (root): {e}"))?;
    unsafe { target.SetRoot(&root_visual) }.map_err(|e| format!("SetRoot: {e}"))?;
    let webview_visual = unsafe { device.CreateVisual() }
        .map_err(|e| format!("CreateVisual (webview): {e}"))?;
    unsafe { root_visual.AddVisual(&webview_visual, true, None::<&IDCompositionVisual>) }
        .map_err(|e| format!("AddVisual: {e}"))?;

    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    apply_clip(&device, &root_visual, width, height)?;

    // A composition controller also implements ICoreWebView2Controller; that is
    // where Bounds / CoreWebView2 live.
    let controller = composition_controller
        .cast::<ICoreWebView2Controller>()
        .map_err(|e| format!("cast to ICoreWebView2Controller: {e}"))?;
    unsafe {
        controller
            .SetBounds(RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            })
            .map_err(|e| format!("SetBounds: {e}"))?;
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            let _ = controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 5,
                G: 5,
                B: 5,
            });
        }
        controller
            .SetIsVisible(true)
            .map_err(|e| format!("SetIsVisible: {e}"))?;
        composition_controller
            .SetRootVisualTarget(&webview_visual)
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
    unsafe {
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
    }

    let playback = Arc::new(Mutex::new(PlaybackTracker::default()));
    let message_playback = Arc::clone(&playback);
    let message_handler = WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
        if let Some(args) = args {
            let mut value = PWSTR::null();
            if unsafe { args.TryGetWebMessageAsString(&mut value) }.is_ok() {
                let message = take_pwstr(value);
                if !message.contains("\"type\":\"video-progress\"") {
                    eprintln!("wallpaper-live-host: page: {message}");
                }
                if let Ok(mut tracker) = message_playback.lock() {
                    tracker.on_page_message(&message);
                }
            }
        }
        Ok(())
    }));
    let mut message_token = 0i64;
    unsafe { webview.add_WebMessageReceived(&message_handler, &mut message_token) }
        .map_err(|e| format!("register WebMessageReceived: {e}"))?;

    let paused = Arc::new(AtomicBool::new(false));
    let navigation_webview = webview.clone();
    let navigation_paused = Arc::clone(&paused);
    let navigation_playback = Arc::clone(&playback);
    let navigation_handler =
        NavigationCompletedEventHandler::create(Box::new(move |_sender, args| {
            if let Some(args) = args {
                let mut success = windows::core::BOOL(0);
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS(0);
                let ok = unsafe { args.IsSuccess(&mut success) }.is_ok() && success.as_bool();
                let error_status = if unsafe { args.WebErrorStatus(&mut status) }.is_ok() {
                    status.0
                } else {
                    -1
                };
                eprintln!("wallpaper-live-host: navigation completed success={ok} web_error_status={error_status}");
                if let Ok(mut tracker) = navigation_playback.lock() {
                    tracker.on_navigation(ok, error_status);
                }
            }
            if let Err(error) = apply_paused_script(
                &navigation_webview,
                navigation_paused.load(Ordering::SeqCst),
            ) {
                eprintln!("wallpaper-live-host: reapply pause state: {error}");
            }
            Ok(())
        }));
    let mut navigation_token = 0i64;
    unsafe { webview.add_NavigationCompleted(&navigation_handler, &mut navigation_token) }
        .map_err(|e| format!("register NavigationCompleted: {e}"))?;

    let url = format!(
        "https://wallpaper.local/player.html?file={}",
        url_encode(&file_name)
    );
    let url_wide = wide(&url);
    unsafe { webview.Navigate(PCWSTR(url_wide.as_ptr())) }
        .map_err(|e| format!("Navigate: {e}"))?;

    Ok(Player {
        controller,
        _device: device,
        _target: target,
        _root_visual: root_visual,
        _webview_visual: webview_visual,
        _composition_controller: composition_controller,
        paused,
        playback,
    })
}

pub(crate) fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

fn apply_clip(
    device: &IDCompositionDevice,
    root_visual: &IDCompositionVisual,
    width: i32,
    height: i32,
) -> Result<(), String> {
    unsafe {
        let clip = device
            .CreateRectangleClip()
            .map_err(|e| format!("CreateRectangleClip: {e}"))?;
        clip.SetLeft2(0.0)
            .map_err(|e| format!("clip left: {e}"))?;
        clip.SetTop2(0.0)
            .map_err(|e| format!("clip top: {e}"))?;
        clip.SetRight2(width as f32)
            .map_err(|e| format!("clip right: {e}"))?;
        clip.SetBottom2(height as f32)
            .map_err(|e| format!("clip bottom: {e}"))?;
        root_visual
            .SetClip(&clip)
            .map_err(|e| format!("SetClip: {e}"))
    }
}

fn pause_script(paused: bool) -> String {
    format!(
        "(function(){{if(typeof window.__wsSetPaused==='function'){{window.__wsSetPaused({paused});}}}})();"
    )
}

fn apply_paused_script(webview: &ICoreWebView2, paused: bool) -> Result<(), String> {
    let js = pause_script(paused);
    let handler = ExecuteScriptCompletedHandler::create(Box::new(|result, _json| {
        if let Err(error) = result {
            eprintln!("wallpaper-live-host: pause script failed: {error}");
        }
        Ok(())
    }));
    unsafe {
        let js = CoTaskMemPWSTR::from(js.as_str());
        webview
            .ExecuteScript(*js.as_ref().as_pcwstr(), &handler)
            .map_err(|e| format!("execute pause script: {e}"))
    }
}

/// Remember and asynchronously apply the requested media pause state.
///
/// The state is stored on the player so the `NavigationCompleted` handler can
/// reapply it if the page was still loading when this was called.
pub fn set_paused(player: &Player, paused: bool) {
    player.paused.store(paused, Ordering::SeqCst);
    match unsafe { player.controller.CoreWebView2() } {
        Ok(webview) => {
            if let Err(error) = apply_paused_script(&webview, paused) {
                eprintln!("wallpaper-live-host: apply paused={paused}: {error}");
            }
            set_memory_usage_target(&webview, paused);
        }
        Err(error) => {
            eprintln!("wallpaper-live-host: get webview for paused={paused}: {error}");
        }
    }
}

/// Let Chromium trim page memory while media is paused; restore normal level
/// before resuming playback so frame pacing is unaffected.
fn set_memory_usage_target(webview: &ICoreWebView2, paused: bool) {
    let Ok(webview19) = webview.cast::<ICoreWebView2_19>() else {
        return;
    };
    let level = if paused {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    if let Err(error) = unsafe { webview19.SetMemoryUsageTargetLevel(level) } {
        eprintln!("wallpaper-live-host: set memory target paused={paused}: {error}");
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_script_applies_requested_state() {
        assert!(pause_script(true).contains("__wsSetPaused(true)"));
        assert!(pause_script(false).contains("__wsSetPaused(false)"));
        assert!(pause_script(true).contains("typeof window.__wsSetPaused==='function'"));
    }

    #[test]
    fn url_encodes_file_names_for_query_string() {
        assert_eq!(url_encode("sakura blade.mp4"), "sakura%20blade.mp4");
        assert_eq!(url_encode("plain-1_2.mp4"), "plain-1_2.mp4");
    }

    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\C:\videos\rain.mp4")),
            PathBuf::from(r"C:\videos\rain.mp4")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\rain.mp4")),
            PathBuf::from(r"\\server\share\rain.mp4")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"C:\videos\rain.mp4")),
            PathBuf::from(r"C:\videos\rain.mp4")
        );
    }

    #[test]
    fn page_messages_gate_playing_until_video_is_ready() {
        let mut tracker = PlaybackTracker::default();
        assert!(!tracker.status().can_report_playing(false));
        tracker.on_page_message(r#"{"type":"video-state","readyState":1}"#);
        assert!(!tracker.status().can_report_playing(false));

        tracker.on_page_message(r#"{"type":"video-ready","readyState":2}"#);
        assert!(tracker.status().ready);
        assert!(!tracker.status().can_report_playing(false));
        assert!(tracker.status().can_report_playing(true));

        tracker.on_page_message(r#"{"type":"video-playing","readyState":4,"paused":false}"#);
        assert!(tracker.status().playing);
        assert!(tracker.status().can_report_playing(false));
        assert!(tracker.status().error.is_none());
    }

    #[test]
    fn video_error_message_blocks_reporting_and_surfaces_reason() {
        let mut tracker = PlaybackTracker::default();
        tracker.on_page_message(r#"{"type":"video-playing","readyState":4}"#);
        tracker.on_page_message(r#"{"type":"video-error","errorCode":4,"errorMessage":""}"#);
        let status = tracker.status();
        assert!(!status.playing);
        assert!(!status.can_report_playing(false));
        assert_eq!(
            status.error.as_deref(),
            Some("video format is not supported or the file is missing")
        );

        let mut decoded = PlaybackTracker::default();
        decoded.on_page_message(
            r#"{"type":"video-error","errorCode":3,"errorMessage":"decode failed"}"#,
        );
        assert_eq!(
            decoded.status().error.as_deref(),
            Some("video could not be decoded: decode failed")
        );
    }

    #[test]
    fn play_rejection_reports_error_unless_aborted_by_pause() {
        let mut tracker = PlaybackTracker::default();
        tracker.on_page_message(
            r#"{"type":"play-rejected","name":"AbortError","message":"AbortError: interrupted"}"#,
        );
        assert!(tracker.status().error.is_none());

        tracker.on_page_message(
            r#"{"type":"play-rejected","name":"NotAllowedError","message":"NotAllowedError: autoplay blocked"}"#,
        );
        assert_eq!(
            tracker.status().error.as_deref(),
            Some("video playback could not start: NotAllowedError: autoplay blocked")
        );
    }

    #[test]
    fn navigation_failure_reports_error() {
        let mut tracker = PlaybackTracker::default();
        tracker.on_navigation(false, -2147012867);
        let status = tracker.status();
        assert!(!status.can_report_playing(false));
        assert_eq!(
            status.error.as_deref(),
            Some("player page failed to load (WebView2 error -2147012867)")
        );
    }

    #[test]
    fn progress_messages_advance_playback_and_detect_stall() {
        let mut tracker = PlaybackTracker::default();
        let t0 = Instant::now();
        let timeout = Duration::from_millis(1500);
        tracker.on_page_message_at(
            r#"{"type":"video-playing","currentTime":1.0,"paused":false}"#,
            t0,
        );
        let status = tracker.status();
        assert_eq!(status.last_progress_at(), Some(t0));
        assert!(!status.stalled_for(t0 + Duration::from_millis(1499), timeout));
        assert!(status.stalled_for(t0 + timeout, timeout));

        let t1 = t0 + Duration::from_millis(500);
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":2.0,"paused":false}"#,
            t1,
        );
        let status = tracker.status();
        assert_eq!(status.last_progress_at(), Some(t1));
        assert!(!status.stalled_for(t0 + Duration::from_millis(1999), timeout));
        assert!(status.stalled_for(t0 + Duration::from_millis(2000), timeout));

        // A repeated timestamp is not progress.
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":2.0,"paused":false}"#,
            t0 + Duration::from_millis(900),
        );
        assert_eq!(tracker.status().last_progress_at(), Some(t1));
    }

    #[test]
    fn loop_wrap_counts_as_progress() {
        let mut tracker = PlaybackTracker::default();
        let t0 = Instant::now();
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":14.9,"paused":false}"#,
            t0,
        );
        let t1 = t0 + Duration::from_millis(1000);
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":0.001,"paused":false}"#,
            t1,
        );
        assert_eq!(tracker.status().last_progress_at(), Some(t1));
    }

    #[test]
    fn paused_and_error_states_do_not_count_as_healthy_progress() {
        let mut tracker = PlaybackTracker::default();
        let t0 = Instant::now();
        let timeout = Duration::from_millis(1000);
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":1.0,"paused":false}"#,
            t0,
        );
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":2.0,"paused":true}"#,
            t0 + Duration::from_millis(500),
        );
        assert_eq!(tracker.status().last_progress_at(), Some(t0));

        let mut paused = PlaybackTracker::default();
        paused.on_page_message_at(
            r#"{"type":"video-progress","currentTime":1.0,"paused":true}"#,
            t0,
        );
        assert_eq!(paused.status().last_progress_at(), None);

        tracker.on_page_message_at(
            r#"{"type":"video-error","errorCode":3,"errorMessage":"decode failed","currentTime":3.0,"paused":false}"#,
            t0 + Duration::from_millis(600),
        );
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":4.0,"paused":false}"#,
            t0 + Duration::from_millis(700),
        );
        let status = tracker.status();
        assert!(status.error.is_some());
        assert!(!status.stalled_for(t0 + timeout, timeout));
        assert!(!status.stalled_for(t0 + Duration::from_millis(5000), timeout));
    }

    #[test]
    fn reset_progress_restarts_grace_window() {
        let mut tracker = PlaybackTracker::default();
        let t0 = Instant::now();
        let timeout = Duration::from_millis(1000);
        tracker.on_page_message_at(
            r#"{"type":"video-playing","currentTime":1.0,"paused":false}"#,
            t0,
        );
        let reset_at = t0 + Duration::from_millis(900);
        tracker.reset_progress(reset_at);
        let status = tracker.status();
        assert_eq!(status.last_progress_at(), Some(reset_at));
        assert!(!status.stalled_for(t0 + Duration::from_millis(1899), timeout));
        assert!(status.stalled_for(t0 + Duration::from_millis(1900), timeout));

        // Same currentTime after reset counts as fresh progress.
        let t1 = t0 + Duration::from_millis(1000);
        tracker.on_page_message_at(
            r#"{"type":"video-progress","currentTime":1.0,"paused":false}"#,
            t1,
        );
        assert_eq!(tracker.status().last_progress_at(), Some(t1));

        // Not playing yet means not stalled.
        let mut idle = PlaybackTracker::default();
        idle.reset_progress(t0);
        assert!(!idle.status().stalled_for(t0 + timeout, timeout));
    }
}
