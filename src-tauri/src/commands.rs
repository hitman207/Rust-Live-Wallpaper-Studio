//! Tauri commands. Every command returns `Result<T, String>` with a friendly message.

use crate::desktop_monitor::{DesktopSnapshot, LiveOps, WallpaperSource};
use crate::models::{
    AppInfo, DesktopMode, DesktopState, LibraryFilter, LiveStatus, ProviderInfo, RemoteWallpaper,
    SearchQuery, Settings, Wallpaper, WallpaperKind,
};
use crate::static_wallpaper;
use crate::state::AppState;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        library_root: state.paths.root.to_string_lossy().into_owned(),
        db_path: state.paths.db_path.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().unwrap().clone())
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    settings.save(&state.db)?;
    *state.settings.lock().unwrap() = settings.clone();
    state.live.update_policy(&settings);
    app.emit("settings-changed", &settings)
        .map_err(|e| format!("could not notify settings change: {e}"))?;
    Ok(settings)
}

#[tauri::command]
pub fn get_providers(state: State<'_, AppState>) -> Result<Vec<ProviderInfo>, String> {
    Ok(state.providers.iter().map(|provider| provider.info()).collect())
}

#[tauri::command]
pub async fn search_remote(
    state: State<'_, AppState>,
    provider: String,
    query: SearchQuery,
) -> Result<crate::models::SearchPage, String> {
    let provider = state
        .providers
        .iter()
        .find(|candidate| candidate.info().id == provider)
        .ok_or_else(|| "Unknown provider".to_string())?;
    let mut query = query;
    if query.page == 0 {
        query.page = 1;
    }
    provider.search(&query).await
}

#[tauri::command]
pub async fn download_remote(
    app: AppHandle,
    state: State<'_, AppState>,
    item: RemoteWallpaper,
) -> Result<Wallpaper, String> {
    let emit_app = app.clone();
    let changed_app = app.clone();
    state
        .downloads
        .download(
            item,
            &move |event| {
                let _ = emit_app.emit("download-progress", event);
            },
            &move || {
                let _ = changed_app.emit("library-changed", ());
            },
        )
        .await
}

#[tauri::command]
pub fn pick_import_files(app: AppHandle) -> Result<Vec<String>, String> {
    let paths = app
        .dialog()
        .file()
        .add_filter("Wallpapers", &["jpg", "jpeg", "png", "webp", "bmp", "mp4", "webm", "gif"])
        .blocking_pick_files()
        .unwrap_or_default();
    Ok(paths
        .into_iter()
        .map(|path| path.to_string())
        .collect())
}

#[tauri::command]
pub async fn import_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<crate::models::ImportReport, String> {
    let library = state.clone_library();
    tauri::async_runtime::spawn_blocking(move || library.import_files(paths))
        .await
        .map_err(|e| format!("import failed: {e}"))
}

#[tauri::command]
pub fn list_library(
    state: State<'_, AppState>,
    filter: LibraryFilter,
    search: Option<String>,
) -> Result<Vec<Wallpaper>, String> {
    Ok(state.library.list(filter, search.as_deref()))
}

#[tauri::command]
pub fn get_library_counts(state: State<'_, AppState>) -> Result<crate::models::LibraryCounts, String> {
    Ok(state.library.counts())
}

#[tauri::command]
pub fn set_favorite(
    state: State<'_, AppState>,
    id: String,
    favorite: bool,
) -> Result<Wallpaper, String> {
    state.library.set_favorite(&id, favorite)
}

#[tauri::command]
pub fn remove_wallpaper(state: State<'_, AppState>, id: String) -> Result<(), String> {
    if state.live.status().wallpaper_id.as_deref() == Some(id.as_str()) {
        state.live.stop();
    }
    if state.db.get_meta("static_wallpaper_id").as_deref() == Some(id.as_str()) {
        let _ = state.db.set_meta("static_wallpaper_id", "");
        let _ = state.db.set_meta("static_wallpaper_path", "");
    }
    state.library.remove(&id)
}

#[tauri::command]
pub fn reveal_wallpaper(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.library.reveal(&id)
}

#[tauri::command]
pub fn open_library_folder(state: State<'_, AppState>) -> Result<(), String> {
    state.library.open_folder()
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|_| "Invalid URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http and https URLs can be opened".to_string());
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| format!("could not open link: {e}"))
}

fn desktop_state(state: &AppState) -> DesktopState {
    let static_id = state
        .db
        .get_meta("static_wallpaper_id")
        .filter(|id| !id.is_empty())
        .filter(|id| state.db.get(id).is_some());
    let mode = if state.live.is_active() {
        DesktopMode::Live
    } else if static_id.is_some() {
        DesktopMode::Static
    } else {
        DesktopMode::None
    };
    DesktopState {
        mode,
        static_wallpaper_id: static_id,
        live: state.live.status(),
    }
}

#[tauri::command]
pub async fn set_static_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<DesktopState, String> {
    let wallpaper = state.db.get(&id).ok_or_else(|| "Wallpaper not found".to_string())?;
    if wallpaper.kind != WallpaperKind::Image {
        return Err("Only static images can be set as wallpaper".to_string());
    }
    let source = PathBuf::from(&wallpaper.path);
    let managed = source.starts_with(&state.paths.images_dir)
        || source.starts_with(&state.paths.downloads_dir);
    if !managed || !source.is_file() {
        return Err("The wallpaper file is missing or outside the library".to_string());
    }
    if state.live.is_active() {
        state.live.stop();
    }
    let format = wallpaper.format.clone();
    let cache = state.paths.thumbs_dir.parent().unwrap_or(&state.paths.thumbs_dir).join("desktop");
    let source_id = id.clone();
    let target = tauri::async_runtime::spawn_blocking(move || {
        static_wallpaper::prepare_static_source(&source_id, &source, &format, &cache)
    })
    .await
    .map_err(|e| format!("wallpaper preparation failed: {e}"))??;
    let apply_target = target.clone();
    tauri::async_runtime::spawn_blocking(move || static_wallpaper::set_desktop_wallpaper(&apply_target))
        .await
        .map_err(|e| format!("wallpaper apply failed: {e}"))??;

    state.db.set_meta("static_wallpaper_id", &id)?;
    state.db.set_meta("static_wallpaper_path", &target.to_string_lossy())?;
    let snapshot = DesktopSnapshot {
        mode: DesktopMode::Static,
        static_id: Some(id.clone()),
        expected_path: Some(static_wallpaper::normalize_wallpaper_path(&target.to_string_lossy())),
        live_baseline: None,
    };
    state.monitor.set_snapshot(snapshot);
    let result = desktop_state(&state);
    app.emit("desktop-changed", &result)
        .map_err(|e| format!("could not notify desktop change: {e}"))?;
    Ok(result)
}

#[tauri::command]
pub fn set_live_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<LiveStatus, String> {
    let wallpaper = state.db.get(&id).ok_or_else(|| "Wallpaper not found".to_string())?;
    if wallpaper.kind != WallpaperKind::Live {
        return Err("Only live wallpapers can be played".to_string());
    }
    let path = PathBuf::from(&wallpaper.path);
    if !path.starts_with(&state.paths.live_dir) || !path.is_file() {
        return Err("The live wallpaper file is missing or outside the library".to_string());
    }
    let settings = state.settings.lock().unwrap().clone();
    let status = state.live.start(&wallpaper, &settings)?;

    let _ = app.state::<crate::tray::LiveTray>().sync_status(&status);
    Ok(status)
}

#[tauri::command]
pub fn pause_live(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<LiveStatus, String> {
    let status = state.live.pause(paused)?;
    let _ = app.state::<crate::tray::LiveTray>().sync_status(&status);
    Ok(status)
}

#[tauri::command]
pub fn stop_live(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LiveStatus, String> {
    let status = state.live.stop();
    let _ = app.state::<crate::tray::LiveTray>().sync_status(&status);
    Ok(status)
}

#[tauri::command]
pub fn get_desktop_state(state: State<'_, AppState>) -> Result<DesktopState, String> {
    Ok(desktop_state(&state))
}

/// Adapters used by the desktop monitor thread without holding a DB lock.
pub struct DbWallpaperSource {
    pub paths: Vec<(String, String)>,
    pub current: std::sync::Mutex<Option<String>>,
}

impl WallpaperSource for DbWallpaperSource {
    fn get_current(&self) -> Option<String> {
        self.current.lock().unwrap().clone()
    }
}

impl AppState {
    pub fn clone_library(&self) -> crate::library::Library {
        crate::library::Library::new(
            self.paths.clone(),
            self.db.clone(),
            Box::new(|| {}),
        )
    }
}
