pub mod auto_rotation;
pub mod autostart;
pub mod commands;
pub mod credentials;
pub mod db;
pub mod desktop_monitor;
pub mod downloads;
pub mod error;
pub mod library;
pub mod live_manager;
pub mod media_probe;
pub mod models;
pub mod paths;
pub mod providers;
pub mod settings;
pub mod shortcut;
pub mod state;
pub mod static_wallpaper;
pub mod thumbnails;
pub mod tray;
pub mod update_check;
pub mod wallpaper_history;

use crate::commands::{
    apply_next_wallpaper, apply_previous_wallpaper, apply_revert_wallpaper, check_for_update,
    clear_provider_credentials, download_remote, get_app_info, get_auto_rotation,
    get_credential_status, get_desktop_state, get_library_counts, get_providers, get_settings,
    import_files, list_library, next_wallpaper, open_external, open_library_folder, pause_live,
    pick_import_files, previous_wallpaper, remove_wallpaper, reveal_wallpaper, revert_wallpaper,
    search_remote, set_auto_rotation, set_favorite, set_live_wallpaper, set_provider_credentials,
    set_static_wallpaper, stop_live, update_settings,
};
use crate::db::Db;
use crate::desktop_monitor::{LiveOps, WallpaperSource};
use crate::live_manager::LiveManager;
use crate::models::{DesktopMode, DesktopState, Settings};
use crate::paths::AppPaths;
use crate::state::AppState;
use crate::tray::{LiveTray, TrayActions};
use std::sync::Arc;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

struct WindowsWallpaperSource;

impl WallpaperSource for WindowsWallpaperSource {
    fn get_current(&self) -> Option<String> {
        static_wallpaper::current_desktop_wallpaper().ok().flatten()
    }
}

impl LiveOps for Arc<LiveManager> {
    fn is_active(&self) -> bool {
        LiveManager::is_active(self)
    }

    fn stop_live(&self) {
        let _ = LiveManager::stop(self);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = tray::show_main_window(app, "main");
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = AppPaths::discover().expect("could not locate application folders");
            paths.ensure_dirs().expect("could not create application folders");
            // Static scope uses $PICTURE/$LOCALDATA, which can diverge from the
            // runtime known folders (e.g. OneDrive-redirected Pictures).
            app.asset_protocol_scope().allow_directory(&paths.root, true)?;
            app.asset_protocol_scope().allow_directory(&paths.thumbs_dir, true)?;
            // Launch showing the main window; closing it keeps the app in the tray
            // and the window is reopened by double-clicking the tray icon or from
            // the tray "Open Wallpaper Studio" item.
            // Only a packaged build should own the desktop shortcut: the debug
            // binary needs the Vite dev server and opens a console window.
            #[cfg(not(debug_assertions))]
            if let (Ok(desktop), Ok(exe)) = (AppPaths::desktop_dir(), std::env::current_exe()) {
                let _ = shortcut::ensure_desktop_shortcut(&desktop, &exe);
            }
            let db = Db::open(&paths.db_path).expect("could not open the library database");
            let settings = Settings::load(&db).expect("could not load settings");
            // Keep the startup entry pointing at this executable (e.g. after a move).
            #[cfg(not(debug_assertions))]
            if settings.launch_on_startup {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = autostart::set_enabled(true, &exe);
                }
            }
            let launched_from_startup = autostart::is_autostart_launch(std::env::args());
            let state = AppState::new(paths, db, settings, app.handle().clone())?;

            let live = Arc::clone(&state.live);
            let actions = TrayActions {
                open: Arc::new(|app| {
                    let _ = tray::show_main_window(app, "main");
                }),
                toggle_pause: Arc::new(move |app| {
                    let paused = live.status().phase == crate::models::LivePhase::PausedUser;
                    let status = live.pause(!paused).unwrap_or_else(|_| live.status());
                    let _ = app.state::<LiveTray>().sync_status(&status);
                }),
                stop: Arc::new(|app| {
                    if let Some(state) = app.try_state::<AppState>() {
                        let status = state.live.stop();
                        let _ = app.state::<LiveTray>().sync_status(&status);
                    }
                }),
                change_wallpaper: Arc::new(move |app| {
                    let Some(state) = app.try_state::<AppState>() else {
                        return;
                    };
                    if let Ok(desktop) = apply_next_wallpaper(state) {
                        let _ = app.emit("desktop-changed", &desktop);
                        if let Some(tray) = app.try_state::<LiveTray>() {
                            let _ = tray.sync_status(&desktop.live);
                        }
                    }
                }),
                previous_wallpaper: Arc::new(move |app| {
                    let Some(state) = app.try_state::<AppState>() else {
                        return;
                    };
                    if let Ok(desktop) = apply_previous_wallpaper(state) {
                        let _ = app.emit("desktop-changed", &desktop);
                        if let Some(tray) = app.try_state::<LiveTray>() {
                            let _ = tray.sync_status(&desktop.live);
                        }
                    }
                }),
                revert_wallpaper: Arc::new(move |app| {
                    let Some(state) = app.try_state::<AppState>() else {
                        return;
                    };
                    if let Ok(desktop) = apply_revert_wallpaper(state) {
                        let _ = app.emit("desktop-changed", &desktop);
                        if let Some(tray) = app.try_state::<LiveTray>() {
                            let _ = tray.sync_status(&desktop.live);
                        }
                    }
                }),
                quit: Arc::new(|app| {
                    if let Some(state) = app.try_state::<AppState>() {
                        state.live.stop();
                    }
                    app.exit(0);
                }),
            };
            let tray = LiveTray::build(app.handle(), actions)?;
            app.manage(tray);

            let monitor_db = state.db.clone();
            let monitor_app = app.handle().clone();
            let monitor_live = Arc::clone(&state.live);
            let known_paths = move || {
                monitor_db
                    .list(models::LibraryFilter::All, None)
                    .into_iter()
                    .map(|item| (item.id, item.path))
                    .collect::<Vec<_>>()
            };
            let emit = move |mode: DesktopMode, static_wallpaper_id: Option<String>| {
                let _ = monitor_app.emit(
                    "desktop-changed",
                    DesktopState {
                        mode,
                        static_wallpaper_id,
                        live: monitor_live.status(),
                    },
                );
            };
            Arc::clone(&state.monitor).spawn(
                WindowsWallpaperSource,
                Arc::clone(&state.live),
                known_paths,
                emit,
            );

            app.manage(state);
            let rotation_handle = app.handle().clone();
            std::thread::Builder::new()
                .name("auto-rotation".into())
                .spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    if let Some(state) = rotation_handle.try_state::<AppState>() {
                        auto_rotation::tick(
                            &rotation_handle,
                            state.inner(),
                            auto_rotation::now_ms(),
                        );
                    }
                })?;
            if !launched_from_startup {
                let _ = tray::show_main_window(app.handle(), "main");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            check_for_update,
            get_settings,
            update_settings,
            get_providers,
            get_credential_status,
            set_provider_credentials,
            clear_provider_credentials,
            search_remote,
            download_remote,
            pick_import_files,
            import_files,
            list_library,
            get_library_counts,
            set_favorite,
            remove_wallpaper,
            reveal_wallpaper,
            open_library_folder,
            open_external,
            set_static_wallpaper,
            set_live_wallpaper,
            pause_live,
            stop_live,
            get_desktop_state,
            get_auto_rotation,
            set_auto_rotation,
            next_wallpaper,
            previous_wallpaper,
            revert_wallpaper
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                // Closing the window never quits: the app keeps running in the
                // tray and only the tray "Quit" item exits the process.
                api.prevent_close();
                tray::set_webview_suspended(window.app_handle(), "main", true);
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
                if let Some(state) = app.try_state::<AppState>() {
                    state.live.stop();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use tauri::path::BaseDirectory;

    #[test]
    fn asset_scope_uses_valid_base_directories() {
        let conf_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(conf_path).unwrap()).unwrap();
        let scope = config["app"]["security"]["assetProtocol"]["scope"]
            .as_array()
            .unwrap();
        let mut saw_thumbs = false;
        for entry in scope {
            let entry = entry.as_str().unwrap();
            let variable = entry.split(['/', '\\']).next().unwrap();
            let base = BaseDirectory::from_variable(variable);
            assert!(
                base.is_some(),
                "invalid assetProtocol scope variable in {entry:?}"
            );
            if entry.to_ascii_lowercase().contains("cache") {
                saw_thumbs = true;
                assert!(
                    matches!(base, Some(BaseDirectory::LocalData)),
                    "thumbs scope must resolve to the local app data root, not $APPLOCALDATA: {entry:?}"
                );
            }
        }
        assert!(saw_thumbs, "expected a cache/thumbs entry in assetProtocol scope");
    }
}
