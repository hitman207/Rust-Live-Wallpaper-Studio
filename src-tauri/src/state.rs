//! Process-wide state shared by all Tauri commands.

use crate::credentials::Credentials;
use crate::db::Db;
use crate::desktop_monitor::{DesktopMonitor, DesktopSnapshot};
use crate::downloads::DownloadManager;
use crate::error::AppError;
use crate::library::Library;
use crate::live_manager::LiveManager;
use crate::models::{LivePhase, Settings};
use crate::paths::AppPaths;
use crate::providers::{self, Provider};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Db,
    pub settings: Mutex<Settings>,
    pub http: reqwest::Client,
    pub library: Library,
    pub downloads: DownloadManager,
    pub credentials: Credentials,
    pub providers: Vec<Box<dyn Provider>>,
    pub live: Arc<LiveManager>,
    pub monitor: Arc<DesktopMonitor>,
    pub monitor_snapshot: Mutex<DesktopSnapshot>,
}

impl AppState {
    pub fn new(paths: AppPaths, db: Db, settings: Settings, app: AppHandle) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .user_agent("WallpaperStudio/0.1 (personal desktop wallpaper app)")
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::msg(format!("could not create HTTP client: {e}")))?;

        let emit_app = app.clone();
        let library = Library::new(
            paths.clone(),
            db.clone(),
            Box::new(move || {
                let _ = emit_app.emit("library-changed", ());
            }),
        );
        let downloads = DownloadManager::new(paths.clone(), db.clone(), http.clone());
        let credentials = Credentials::load();
        let providers = providers::registry(http.clone(), credentials.clone());

        let live_app = app.clone();
        let live = Arc::new(LiveManager::new(move |status| {
            let _ = live_app.emit("live-status", status);
            if let Some(tray) = live_app.try_state::<crate::tray::LiveTray>() {
                let _ = tray.sync_status(status);
            }
            if status.phase == LivePhase::Error {
                if let Some(window) = live_app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        }));

        let monitor = Arc::new(DesktopMonitor::new(DesktopSnapshot::default()));

        Ok(Self {
            paths,
            db,
            settings: Mutex::new(settings),
            http,
            library,
            downloads,
            credentials,
            providers,
            live,
            monitor,
            monitor_snapshot: Mutex::new(DesktopSnapshot::default()),
        })
    }
}
