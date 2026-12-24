//! System-tray integration.
//!
//! The app keeps running in the background, so the tray icon is always visible
//! while the process is alive. Menu actions are supplied by `lib.rs` as
//! callbacks so this module never reaches into `AppState` and can be built
//! independently of the live manager wiring.

use crate::models::{LivePhase, LiveStatus};
use std::sync::Arc;
use tauri::menu::{MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

/// Callbacks invoked by the tray menu items. `lib.rs` supplies closures that
/// read `AppState` and call into `LiveManager`.
pub struct TrayActions {
    pub open: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub toggle_pause: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub stop: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub quit: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub change_wallpaper: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub previous_wallpaper: Arc<dyn Fn(&AppHandle) + Send + Sync>,
    pub revert_wallpaper: Arc<dyn Fn(&AppHandle) + Send + Sync>,
}

/// Owns the tray icon and the live-playback menu items whose state changes
/// with the reported live phase.
pub struct LiveTray {
    icon: TrayIcon,
    toggle: MenuItem<tauri::Wry>,
    stop: MenuItem<tauri::Wry>,
}

fn is_open_double_click(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        }
    )
}

fn is_user_paused(phase: LivePhase) -> bool {
    phase == LivePhase::PausedUser
}

fn pause_label(phase: LivePhase) -> &'static str {
    if is_user_paused(phase) {
        "Resume live wallpaper"
    } else {
        "Pause live wallpaper"
    }
}

fn pause_enabled(phase: LivePhase) -> bool {
    !matches!(
        phase,
        LivePhase::Idle | LivePhase::Starting | LivePhase::Error
    )
}

fn stop_enabled(phase: LivePhase) -> bool {
    phase != LivePhase::Idle
}

impl LiveTray {
    /// Build and attach the tray. The icon is visible from the start.
    pub fn build(app: &AppHandle, actions: TrayActions) -> Result<Self, String> {
        let item = |id: &str, label: &str, enabled: bool| {
            MenuItem::with_id(app, id, label, enabled, None::<&str>)
                .map_err(|error| format!("could not build {label} tray item: {error}"))
        };

        let open = item("open", "Open Wallpaper Studio", true)?;
        let next = item("change_wallpaper", "Next wallpaper", true)?;
        let previous = item("previous_wallpaper", "Previous wallpaper", true)?;
        let revert = item("revert_wallpaper", "Restore original wallpaper", true)?;
        // Live-only controls stay disabled until a live session is reported.
        let toggle = item("toggle_pause", "Pause live wallpaper", false)?;
        let stop = item("stop", "Stop live wallpaper", false)?;
        let quit = item("quit", "Quit Wallpaper Studio", true)?;

        let menu = MenuBuilder::new(app)
            .item(&open)
            .separator()
            .item(&next)
            .item(&previous)
            .item(&revert)
            .separator()
            .item(&toggle)
            .item(&stop)
            .separator()
            .item(&quit)
            .build()
            .map_err(|error| format!("could not build tray menu: {error}"))?;

        let on_open = actions.open.clone();
        let on_double_click = actions.open.clone();
        let on_change = actions.change_wallpaper.clone();
        let on_previous = actions.previous_wallpaper.clone();
        let on_revert = actions.revert_wallpaper.clone();
        let on_toggle = actions.toggle_pause.clone();
        let on_stop = actions.stop.clone();
        let on_quit = actions.quit.clone();
        let icon = TrayIconBuilder::with_id("main-tray")
            .icon(
                app.default_window_icon()
                    .ok_or("the app has no default icon")?
                    .clone(),
            )
            .menu(&menu)
            .tooltip("Wallpaper Studio")
            .show_menu_on_left_click(false)
            .on_menu_event(move |app, event| match event.id().as_ref() {
                "open" => on_open(app),
                "change_wallpaper" => on_change(app),
                "previous_wallpaper" => on_previous(app),
                "revert_wallpaper" => on_revert(app),
                "toggle_pause" => on_toggle(app),
                "stop" => on_stop(app),
                "quit" => on_quit(app),
                _ => {}
            })
            .on_tray_icon_event(move |tray, event| {
                if is_open_double_click(&event) {
                    on_double_click(tray.app_handle());
                }
            })
            .build(app)
            .map_err(|error| format!("could not build tray icon: {error}"))?;

        icon.set_visible(true)
            .map_err(|error| format!("could not show tray icon: {error}"))?;

        Ok(Self { icon, toggle, stop })
    }

    /// Toggle tray visibility. The tray is shown at build time and normally
    /// stays visible for the whole session; this stays available for callers
    /// that want to hide it deliberately.
    pub fn set_visible(&self, visible: bool) -> Result<(), String> {
        self.icon
            .set_visible(visible)
            .map_err(|error| format!("could not update tray visibility: {error}"))
    }

    /// Update the live-playback items to match the reported phase. The icon
    /// stays visible regardless of whether a live session is running.
    pub fn sync_status(&self, status: &LiveStatus) -> Result<(), String> {
        self.toggle
            .set_text(pause_label(status.phase))
            .map_err(|error| format!("could not update tray pause label: {error}"))?;
        self.toggle
            .set_enabled(pause_enabled(status.phase))
            .map_err(|error| format!("could not update tray pause state: {error}"))?;
        self.stop
            .set_enabled(stop_enabled(status.phase))
            .map_err(|error| format!("could not update tray stop state: {error}"))
    }
}

/// Hide and suspend the window's WebView2 controller while it sits in the tray
/// so Chromium can release renderer/GPU memory; resume before showing it again.
#[cfg(windows)]
pub fn set_webview_suspended(app: &AppHandle, label: &str, suspend: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::Interface;

    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let _ = window.with_webview(move |platform| unsafe {
        let controller = platform.controller();
        if suspend {
            if let Err(error) = controller.SetIsVisible(false) {
                eprintln!("Wallpaper Studio: hide webview: {error}");
                return;
            }
            let Ok(core) = controller.CoreWebView2() else {
                return;
            };
            set_memory_target(&core, true);
            let Ok(core3) = core.cast::<ICoreWebView2_3>() else {
                return;
            };
            let handler = TrySuspendCompletedHandler::create(Box::new(
                move |result, is_successful| {
                    if let Err(error) = result {
                        eprintln!("Wallpaper Studio: suspend webview: {error}");
                    } else if !is_successful {
                        eprintln!("Wallpaper Studio: webview did not suspend");
                    }
                    Ok(())
                },
            ));
            if let Err(error) = core3.TrySuspend(&handler) {
                eprintln!("Wallpaper Studio: suspend webview: {error}");
            }
        } else {
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                    if let Err(error) = core3.Resume() {
                        eprintln!("Wallpaper Studio: resume webview: {error}");
                    }
                }
                set_memory_target(&core, false);
            }
            if let Err(error) = controller.SetIsVisible(true) {
                eprintln!("Wallpaper Studio: show webview: {error}");
            }
        }
    });
}

/// LOW lets Chromium trim the page's working set while hidden; NORMAL restores
/// it before the window is shown again so rendering stays smooth.
#[cfg(windows)]
fn set_memory_target(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    low: bool,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;

    let Ok(webview19) = webview.cast::<ICoreWebView2_19>() else {
        return;
    };
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    if let Err(error) = unsafe { webview19.SetMemoryUsageTargetLevel(level) } {
        eprintln!("Wallpaper Studio: set memory target low={low}: {error}");
    }
}

#[cfg(not(windows))]
pub fn set_webview_suspended(_app: &AppHandle, _label: &str, _suspend: bool) {}

/// Bring the main window back from the tray, restore and focus it.
pub fn show_main_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(label) {
        set_webview_suspended(app, label, false);
        window
            .show()
            .map_err(|error| format!("could not show main window: {error}"))?;
        window
            .unminimize()
            .map_err(|error| format!("could not restore main window: {error}"))?;
        window
            .set_focus()
            .map_err(|error| format!("could not focus main window: {error}"))?;
    }
    Ok(())
}

/// Convenience callback body for `TrayActions::quit`: stop live playback and
/// exit the process. `lib.rs` may inline the same logic instead.
pub fn quit_after_stop(app: &AppHandle, stop: &dyn Fn(&AppHandle)) {
    stop(app);
    app.emit("tray-quit", ()).ok();
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::tray::TrayIconId;
    use tauri::{PhysicalPosition, Rect};

    fn double_click(button: MouseButton) -> TrayIconEvent {
        TrayIconEvent::DoubleClick {
            id: TrayIconId::new("test"),
            position: PhysicalPosition::new(0.0, 0.0),
            rect: Rect::default(),
            button,
        }
    }

    #[test]
    fn tray_double_click_opens_only_for_left_button() {
        assert!(is_open_double_click(&double_click(MouseButton::Left)));
        assert!(!is_open_double_click(&double_click(MouseButton::Right)));
        assert!(!is_open_double_click(&double_click(MouseButton::Middle)));
    }

    #[test]
    fn tray_pause_state_follows_live_phase() {
        assert!(is_user_paused(LivePhase::PausedUser));
        assert_eq!(pause_label(LivePhase::PausedUser), "Resume live wallpaper");
        assert!(pause_enabled(LivePhase::PausedUser));
        assert!(stop_enabled(LivePhase::PausedUser));

        for phase in [
            LivePhase::Playing,
            LivePhase::PausedFullscreen,
            LivePhase::PausedBattery,
        ] {
            assert!(!is_user_paused(phase), "expected {phase:?} not user-paused");
            assert_eq!(pause_label(phase), "Pause live wallpaper");
            assert!(pause_enabled(phase), "pause should be enabled in {phase:?}");
            assert!(stop_enabled(phase), "stop should be enabled in {phase:?}");
        }

        for phase in [LivePhase::Idle, LivePhase::Starting, LivePhase::Error] {
            assert!(!is_user_paused(phase));
            assert!(!pause_enabled(phase), "pause should be disabled in {phase:?}");
        }
        assert!(!stop_enabled(LivePhase::Idle));
        assert!(stop_enabled(LivePhase::Starting));
        assert!(stop_enabled(LivePhase::Error));
    }
}
