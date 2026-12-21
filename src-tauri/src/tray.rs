//! System-tray integration.
//!
//! The app keeps running in the background, so the tray icon is always visible
//! while the process is alive. Menu actions are supplied by `lib.rs` as
//! callbacks so this module never reaches into `AppState` and can be built
//! independently of the live manager wiring.

use crate::models::LiveStatus;
use std::sync::Arc;
use tauri::menu::{IsMenuItem, Menu, MenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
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

/// Owns the tray icon and the menu item whose label changes with pause state.
pub struct LiveTray {
    icon: TrayIcon,
    toggle: MenuItem<tauri::Wry>,
}

impl LiveTray {
    /// Build and attach the tray. The icon is visible from the start.
    pub fn build(app: &AppHandle, actions: TrayActions) -> Result<Self, String> {
        let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)
            .map_err(|error| format!("could not build Open tray item: {error}"))?;
        let change_wallpaper = MenuItem::with_id(
            app,
            "change_wallpaper",
            "Change wallpaper",
            true,
            None::<&str>,
        )
        .map_err(|error| format!("could not build Change wallpaper tray item: {error}"))?;
        let previous_wallpaper = MenuItem::with_id(
            app,
            "previous_wallpaper",
            "Previous wallpaper",
            true,
            None::<&str>,
        )
        .map_err(|error| format!("could not build Previous wallpaper tray item: {error}"))?;
        let revert_wallpaper = MenuItem::with_id(
            app,
            "revert_wallpaper",
            "Revert to original",
            true,
            None::<&str>,
        )
        .map_err(|error| format!("could not build Revert to original tray item: {error}"))?;
        let toggle = MenuItem::with_id(app, "toggle_pause", "Pause", true, None::<&str>)
            .map_err(|error| format!("could not build Pause tray item: {error}"))?;
        let stop = MenuItem::with_id(app, "stop", "Stop", true, None::<&str>)
            .map_err(|error| format!("could not build Stop tray item: {error}"))?;
        let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)
            .map_err(|error| format!("could not build Quit tray item: {error}"))?;

        let menu = Menu::with_items(
            app,
            &[
                &open as &dyn IsMenuItem<tauri::Wry>,
                &change_wallpaper as &dyn IsMenuItem<tauri::Wry>,
                &previous_wallpaper as &dyn IsMenuItem<tauri::Wry>,
                &revert_wallpaper as &dyn IsMenuItem<tauri::Wry>,
                &toggle as &dyn IsMenuItem<tauri::Wry>,
                &stop as &dyn IsMenuItem<tauri::Wry>,
                &quit as &dyn IsMenuItem<tauri::Wry>,
            ],
        )
        .map_err(|error| format!("could not build tray menu: {error}"))?;

        let on_open = actions.open.clone();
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
            .build(app)
            .map_err(|error| format!("could not build tray icon: {error}"))?;

        icon.set_visible(true)
            .map_err(|error| format!("could not show tray icon: {error}"))?;

        Ok(Self { icon, toggle })
    }

    /// Toggle tray visibility. The tray is shown at build time and normally
    /// stays visible for the whole session; this stays available for callers
    /// that want to hide it deliberately.
    pub fn set_visible(&self, visible: bool) -> Result<(), String> {
        self.icon
            .set_visible(visible)
            .map_err(|error| format!("could not update tray visibility: {error}"))
    }

    /// Swap the pause command label to match the reported phase. The icon stays
    /// visible regardless of whether a live session is running.
    pub fn sync_status(&self, status: &LiveStatus) -> Result<(), String> {
        let label = if status.phase == crate::models::LivePhase::PausedUser {
            "Resume"
        } else {
            "Pause"
        };
        self.toggle
            .set_text(label)
            .map_err(|error| format!("could not update tray pause label: {error}"))
    }
}

/// Bring the main window back from the tray, restore and focus it.
pub fn show_main_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(label) {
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
