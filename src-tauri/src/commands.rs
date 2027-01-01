//! Tauri commands. Every command returns `Result<T, String>` with a friendly message.

use crate::desktop_monitor::{DesktopSnapshot, LiveOps, WallpaperSource};
use crate::models::{
    AppInfo, AutoRotationConfig, AutoRotationState, DesktopMode, DesktopState, LibraryFilter,
    LiveStatus, Origin, ProviderInfo, RemoteWallpaper, SearchQuery, Settings, Wallpaper,
    WallpaperKind,
};
use crate::static_wallpaper;
use crate::state::AppState;
use crate::update_check::{check_latest, UpdateCheck};
use crate::wallpaper_history;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

const NSFW_DISABLED_MESSAGE: &str =
    "NSFW sources are disabled. Enable them in Settings (18+ only).";
const CREDENTIALS_REQUIRED_MESSAGE: &str =
    "This source needs an API key. Add one in Settings to enable it.";

/// NSFW-origin wallpapers follow the live 18+ setting everywhere, not just in
/// provider search and download.
pub(crate) fn origin_is_nsfw(origin: Origin) -> bool {
    matches!(
        origin,
        Origin::Danbooru | Origin::E621 | Origin::Yandere | Origin::Gelbooru | Origin::Rule34
    )
}

fn ensure_origin_allowed(origin: Origin, nsfw_enabled: bool) -> Result<(), String> {
    if !nsfw_enabled && origin_is_nsfw(origin) {
        return Err(NSFW_DISABLED_MESSAGE.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        library_root: state.paths.root.to_string_lossy().into_owned(),
        db_path: state.paths.db_path.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub async fn check_for_update(state: State<'_, AppState>) -> Result<UpdateCheck, String> {
    check_latest(&state.http, "https://api.github.com", env!("CARGO_PKG_VERSION")).await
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
    let startup_changed = {
        let current = state.settings.lock().unwrap();
        current.launch_on_startup != settings.launch_on_startup
    };
    if startup_changed {
        #[cfg(debug_assertions)]
        {
            return Err("Start with Windows is only available in the installed app.".to_string());
        }
        #[cfg(not(debug_assertions))]
        {
            let exe = std::env::current_exe()
                .map_err(|e| format!("could not locate the app executable: {e}"))?;
            crate::autostart::set_enabled(settings.launch_on_startup, &exe)?;
        }
    }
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
pub fn get_credential_status(
    state: State<'_, AppState>,
) -> Result<Vec<crate::credentials::CredentialStatus>, String> {
    Ok(state.credentials.statuses())
}

#[tauri::command]
pub fn set_provider_credentials(
    state: State<'_, AppState>,
    provider: String,
    identifier: String,
    secret: String,
) -> Result<(), String> {
    state.credentials.set(&provider, &identifier, &secret)
}

#[tauri::command]
pub fn clear_provider_credentials(
    state: State<'_, AppState>,
    provider: String,
) -> Result<(), String> {
    state.credentials.clear(&provider)
}

/// Defense in depth: the UI filters providers, but the backend refuses to
/// search or download from a provider unless the live setting allows it and
/// any required API credentials are configured.
fn check_provider_allowed(
    info: &ProviderInfo,
    nsfw_enabled: bool,
    credentials: &crate::credentials::Credentials,
) -> Result<(), String> {
    if !nsfw_enabled && info.filters.iter().any(|filter| filter == "nsfw") {
        return Err(NSFW_DISABLED_MESSAGE.to_string());
    }
    if info.requires_credentials && credentials.get(&info.id).is_none() {
        return Err(CREDENTIALS_REQUIRED_MESSAGE.to_string());
    }
    Ok(())
}

/// Gate a download by the item's provider id using the same rule as search.
fn check_download_allowed(
    providers: &[Box<dyn crate::providers::Provider>],
    credentials: &crate::credentials::Credentials,
    provider_id: &str,
    nsfw_enabled: bool,
) -> Result<(), String> {
    if let Some(provider) = providers.iter().find(|p| p.info().id == provider_id) {
        check_provider_allowed(&provider.info(), nsfw_enabled, credentials)?;
    }
    Ok(())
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
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    check_provider_allowed(&provider.info(), nsfw_enabled, &state.credentials)?;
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
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    check_download_allowed(&state.providers, &state.credentials, &item.provider, nsfw_enabled)?;
    if let Some(provider) = state.providers.iter().find(|p| p.info().id == item.provider) {
        provider.prepare_download(&item.remote_id).await?;
    }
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

/// Apply a library image to the desktop and remember it as the current static
/// wallpaper. Shared by the command and the tray controls; the caller emits
/// `desktop-changed`.
pub fn apply_static(state: &AppState, id: &str) -> Result<DesktopState, String> {
    let wallpaper = state.db.get(id).ok_or_else(|| "Wallpaper not found".to_string())?;
    if wallpaper.kind != WallpaperKind::Image {
        return Err("Only static images can be set as wallpaper".to_string());
    }
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    ensure_origin_allowed(wallpaper.origin, nsfw_enabled)?;
    let source = PathBuf::from(&wallpaper.path);
    let managed = source.starts_with(&state.paths.images_dir)
        || source.starts_with(&state.paths.downloads_dir);
    if !managed || !source.is_file() {
        return Err("The wallpaper file is missing or outside the library".to_string());
    }
    // Remember what the desktop showed before the app changed it, once.
    let current = static_wallpaper::current_desktop_wallpaper().ok().flatten();
    wallpaper_history::ensure_baseline(&state.db, current.as_deref())?;

    if state.live.is_active() {
        state.live.stop();
    }
    let format = wallpaper.format.clone();
    let cache = state.paths.thumbs_dir.parent().unwrap_or(&state.paths.thumbs_dir).join("desktop");
    let target = static_wallpaper::prepare_static_source(id, &source, &format, &cache)?;
    static_wallpaper::set_desktop_wallpaper(&target)?;

    state.db.set_meta("static_wallpaper_id", id)?;
    state.db.set_meta("static_wallpaper_path", &target.to_string_lossy())?;
    let snapshot = DesktopSnapshot {
        mode: DesktopMode::Static,
        static_id: Some(id.to_string()),
        expected_path: Some(static_wallpaper::normalize_wallpaper_path(&target.to_string_lossy())),
        live_baseline: None,
    };
    state.monitor.set_snapshot(snapshot);
    wallpaper_history::record(&state.db, id);
    Ok(desktop_state(state))
}

/// Pick the id after `current` in `ids`, wrapping around. Unknown or missing
/// `current` starts at the first id.
pub(crate) fn next_id(ids: &[String], current: Option<&str>) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let index = current.and_then(|current| ids.iter().position(|id| id == current));
    let next = index.map_or(0, |index| (index + 1) % ids.len());
    Some(ids[next].clone())
}

/// Static wallpaper ids that may be cycled with the 18+ setting as it is now.
fn selectable_static_ids(items: &[Wallpaper], nsfw_enabled: bool) -> Vec<String> {
    items
        .iter()
        .filter(|item| item.kind == WallpaperKind::Image)
        .filter(|item| nsfw_enabled || !origin_is_nsfw(item.origin))
        .map(|item| item.id.clone())
        .collect()
}

/// The id to go back to: walk history backwards, skipping hidden NSFW items
/// and entries that no longer exist in the library.
fn previous_allowed_id(db: &crate::db::Db, nsfw_enabled: bool) -> Option<String> {
    let history = wallpaper_history::list(db);
    history
        .iter()
        .rev()
        .skip(1)
        .filter_map(|id| db.get(id))
        .find(|item| {
            item.kind == WallpaperKind::Image && (nsfw_enabled || !origin_is_nsfw(item.origin))
        })
        .map(|item| item.id)
}

/// Switch to the next static wallpaper in the library.
pub fn apply_next_wallpaper(state: impl Deref<Target = AppState>) -> Result<DesktopState, String> {
    let state: &AppState = &state;
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    let ids = selectable_static_ids(
        &state.db.list(LibraryFilter::All, None),
        nsfw_enabled,
    );
    let current = state.db.get_meta("static_wallpaper_id").filter(|id| !id.is_empty());
    match next_id(&ids, current.as_deref()) {
        Some(id) => apply_static(state, &id),
        None => Err("No static wallpapers in the library".to_string()),
    }
}

/// Go back to the wallpaper applied before the current one.
pub fn apply_previous_wallpaper(state: impl Deref<Target = AppState>) -> Result<DesktopState, String> {
    let state: &AppState = &state;
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    let id = previous_allowed_id(&state.db, nsfw_enabled)
        .ok_or_else(|| "No previous wallpaper to go back to".to_string())?;
    apply_static(&state, &id)
}

/// Restore the wallpaper the desktop had before the app changed it.
pub fn apply_revert_wallpaper(state: impl Deref<Target = AppState>) -> Result<DesktopState, String> {
    let state: &AppState = &state;
    let baseline = wallpaper_history::baseline(&state.db)
        .ok_or_else(|| "No original wallpaper was saved".to_string())?;
    if state.live.is_active() {
        state.live.stop();
    }
    static_wallpaper::set_desktop_wallpaper(Path::new(&baseline))?;
    state.db.set_meta("static_wallpaper_id", "")?;
    state.db.set_meta("static_wallpaper_path", "")?;
    state.monitor.set_snapshot(DesktopSnapshot {
        mode: DesktopMode::None,
        static_id: None,
        expected_path: Some(static_wallpaper::normalize_wallpaper_path(&baseline)),
        live_baseline: None,
    });
    Ok(desktop_state(state))
}

fn emit_desktop(app: &AppHandle, result: DesktopState) -> Result<DesktopState, String> {
    app.emit("desktop-changed", &result)
        .map_err(|e| format!("could not notify desktop change: {e}"))?;
    Ok(result)
}

#[tauri::command]
pub fn set_static_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<DesktopState, String> {
    let result = apply_static(&state, &id)?;
    emit_desktop(&app, result)
}

#[tauri::command]
pub fn next_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DesktopState, String> {
    let result = apply_next_wallpaper(state.inner())?;
    emit_desktop(&app, result)
}

#[tauri::command]
pub fn previous_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DesktopState, String> {
    let result = apply_previous_wallpaper(state.inner())?;
    emit_desktop(&app, result)
}

#[tauri::command]
pub fn revert_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DesktopState, String> {
    let result = apply_revert_wallpaper(state.inner())?;
    emit_desktop(&app, result)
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
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    ensure_origin_allowed(wallpaper.origin, nsfw_enabled)?;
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

#[tauri::command]
pub fn get_auto_rotation(state: State<'_, AppState>) -> Result<AutoRotationState, String> {
    Ok(crate::auto_rotation::load(&state.db))
}

#[tauri::command]
pub fn set_auto_rotation(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AutoRotationConfig,
) -> Result<AutoRotationState, String> {
    let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
    let items = state.db.list(LibraryFilter::All, None);
    let result = crate::auto_rotation::configure(
        &state.db,
        &config,
        &items,
        nsfw_enabled,
        crate::auto_rotation::now_ms(),
    )?;
    app.emit("auto-rotation-changed", &result)
        .map_err(|e| format!("could not notify auto rotation change: {e}"))?;
    Ok(result)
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

#[cfg(test)]
mod tests {
    use super::{
        check_download_allowed, check_provider_allowed, ensure_origin_allowed, next_id,
        origin_is_nsfw, previous_allowed_id, selectable_static_ids, CREDENTIALS_REQUIRED_MESSAGE,
        NSFW_DISABLED_MESSAGE,
    };
    use crate::credentials::Credentials;
    use crate::db::Db;
    use crate::models::{Origin, ProviderInfo, SearchPage, SearchQuery, Wallpaper, WallpaperKind};
    use crate::providers::{Provider, SearchFuture};
    use crate::wallpaper_history;

    fn info(filters: &[&str]) -> ProviderInfo {
        ProviderInfo {
            id: "test".into(),
            name: "Test".into(),
            static_only: true,
            filters: filters.iter().map(|filter| filter.to_string()).collect(),
            requires_credentials: false,
        }
    }

    fn keyed_info(id: &str, filters: &[&str]) -> ProviderInfo {
        ProviderInfo {
            id: id.into(),
            name: id.into(),
            requires_credentials: true,
            ..info(filters)
        }
    }

    struct StubProvider(ProviderInfo);

    impl Provider for StubProvider {
        fn info(&self) -> ProviderInfo {
            self.0.clone()
        }

        fn search<'a>(&'a self, _query: &'a SearchQuery) -> SearchFuture<'a> {
            Box::pin(async { Ok(SearchPage { items: Vec::new(), page: 1, has_more: false, total: None }) })
        }
    }

    fn providers() -> Vec<Box<dyn Provider>> {
        vec![
            Box::new(StubProvider(info(&["minWidth"]))),
            Box::new(StubProvider(ProviderInfo { id: "nsfw-test".into(), ..info(&["minWidth", "nsfw"]) })),
            Box::new(StubProvider(keyed_info("unsplash", &["minWidth"]))),
            Box::new(StubProvider(keyed_info("danbooru", &["minWidth", "nsfw"]))),
        ]
    }

    fn ids() -> Vec<String> {
        ["a", "b", "c"].iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn next_id_walks_forward_and_wraps_around() {
        let ids = ids();
        assert_eq!(next_id(&ids, Some("a")).as_deref(), Some("b"));
        assert_eq!(next_id(&ids, Some("c")).as_deref(), Some("a"));
    }

    #[test]
    fn next_id_starts_at_first_when_current_is_missing_or_unknown() {
        let ids = ids();
        assert_eq!(next_id(&ids, None).as_deref(), Some("a"));
        assert_eq!(next_id(&ids, Some("gone")).as_deref(), Some("a"));
    }

    #[test]
    fn next_id_is_none_without_static_items() {
        assert_eq!(next_id(&[], None), None);
    }

    #[test]
    fn nsfw_provider_requires_live_setting() {
        let credentials = Credentials::in_memory();
        let sfw = info(&["minWidth"]);
        let nsfw = info(&["minWidth", "nsfw"]);
        assert!(check_provider_allowed(&sfw, false, &credentials).is_ok());
        assert!(check_provider_allowed(&sfw, true, &credentials).is_ok());
        assert!(check_provider_allowed(&nsfw, true, &credentials).is_ok());
        assert_eq!(
            check_provider_allowed(&nsfw, false, &credentials).unwrap_err(),
            "NSFW sources are disabled. Enable them in Settings (18+ only)."
        );
    }

    #[test]
    fn providers_with_required_credentials_need_saved_key() {
        let credentials = Credentials::in_memory();
        let keyed_sfw = keyed_info("unsplash", &["minWidth"]);
        let keyed_nsfw = keyed_info("danbooru", &["minWidth", "nsfw"]);
        assert_eq!(
            check_provider_allowed(&keyed_sfw, false, &credentials).unwrap_err(),
            CREDENTIALS_REQUIRED_MESSAGE
        );
        assert_eq!(
            check_provider_allowed(&keyed_nsfw, true, &credentials).unwrap_err(),
            CREDENTIALS_REQUIRED_MESSAGE
        );
        assert_eq!(
            check_provider_allowed(&keyed_nsfw, false, &credentials).unwrap_err(),
            NSFW_DISABLED_MESSAGE
        );

        credentials.set("unsplash", "", "key").unwrap();
        credentials.set("danbooru", "user", "key").unwrap();
        assert!(check_provider_allowed(&keyed_sfw, false, &credentials).is_ok());
        assert!(check_provider_allowed(&keyed_nsfw, true, &credentials).is_ok());
        assert_eq!(
            check_provider_allowed(&keyed_nsfw, false, &credentials).unwrap_err(),
            NSFW_DISABLED_MESSAGE
        );
    }

    #[test]
    fn download_gate_blocks_nsfw_provider_when_disabled() {
        let providers = providers();
        let credentials = Credentials::in_memory();
        let err = check_download_allowed(&providers, &credentials, "nsfw-test", false).unwrap_err();
        assert_eq!(
            err,
            "NSFW sources are disabled. Enable them in Settings (18+ only)."
        );
        assert!(check_download_allowed(&providers, &credentials, "nsfw-test", true).is_ok());
        assert!(check_download_allowed(&providers, &credentials, "test", false).is_ok());
        assert!(check_download_allowed(&providers, &credentials, "unknown", false).is_ok());
        assert_eq!(
            check_download_allowed(&providers, &credentials, "unsplash", false).unwrap_err(),
            CREDENTIALS_REQUIRED_MESSAGE
        );
        credentials.set("unsplash", "", "key").unwrap();
        assert!(check_download_allowed(&providers, &credentials, "unsplash", false).is_ok());

        // Keyed NSFW provider: NSFW-on without key, with key, and NSFW-off with key.
        assert_eq!(
            check_download_allowed(&providers, &credentials, "danbooru", true).unwrap_err(),
            CREDENTIALS_REQUIRED_MESSAGE
        );
        credentials.set("danbooru", "user", "key").unwrap();
        assert!(check_download_allowed(&providers, &credentials, "danbooru", true).is_ok());
        assert_eq!(
            check_download_allowed(&providers, &credentials, "danbooru", false).unwrap_err(),
            NSFW_DISABLED_MESSAGE
        );
    }

    #[tokio::test]
    async fn default_prepare_download_hook_is_a_noop() {
        let provider = StubProvider(info(&["minWidth"]));
        assert!(provider.prepare_download("remote-id").await.is_ok());
    }

    fn wallpaper(id: &str, origin: Origin) -> Wallpaper {
        Wallpaper {
            id: id.into(),
            kind: WallpaperKind::Image,
            title: format!("Item {id}"),
            path: format!(r"C:\library\{id}.jpg"),
            thumb_path: None,
            file_name: format!("{id}.jpg"),
            format: "jpg".into(),
            file_size: 1000,
            width: Some(1920),
            height: Some(1080),
            duration_ms: None,
            favorite: false,
            origin,
            accent_color: None,
            source_id: Some(id.into()),
            source_url: Some(format!("https://example.test/{id}")),
            author: None,
            license: None,
            license_url: None,
            credit_text: None,
            added_at: 1,
        }
    }

    #[test]
    fn nsfw_origins_follow_the_live_setting() {
        for origin in [
            Origin::Danbooru,
            Origin::E621,
            Origin::Yandere,
            Origin::Gelbooru,
            Origin::Rule34,
        ] {
            assert!(origin_is_nsfw(origin), "{origin:?} is an NSFW origin");
            assert_eq!(
                ensure_origin_allowed(origin, false).unwrap_err(),
                NSFW_DISABLED_MESSAGE
            );
            assert!(ensure_origin_allowed(origin, true).is_ok());
        }
        for origin in [
            Origin::Local,
            Origin::Wallhaven,
            Origin::Wikimedia,
            Origin::Nasa,
            Origin::Cleveland,
            Origin::Unsplash,
            Origin::Pixabay,
        ] {
            assert!(!origin_is_nsfw(origin), "{origin:?} is an SFW origin");
            assert!(ensure_origin_allowed(origin, false).is_ok());
        }
    }

    #[test]
    fn next_wallpaper_skips_hidden_nsfw_and_non_static_items() {
        let mut live = wallpaper("live", Origin::Local);
        live.kind = WallpaperKind::Live;
        let items = vec![
            wallpaper("a", Origin::Wallhaven),
            wallpaper("nsfw", Origin::Gelbooru),
            live,
            wallpaper("b", Origin::Wikimedia),
        ];

        let visible = selectable_static_ids(&items, false);
        assert_eq!(visible, vec!["a", "b"]);
        assert_eq!(next_id(&visible, Some("a")).as_deref(), Some("b"));
        assert_eq!(next_id(&visible, Some("b")).as_deref(), Some("a"));

        let all = selectable_static_ids(&items, true);
        assert_eq!(all, vec!["a", "nsfw", "b"]);
        assert_eq!(next_id(&all, Some("a")).as_deref(), Some("nsfw"));
    }

    #[test]
    fn previous_wallpaper_skips_hidden_nsfw_missing_and_non_static_entries() {
        let db = Db::open_in_memory().unwrap();
        for (id, origin) in [
            ("a", Origin::Wallhaven),
            ("n", Origin::Danbooru),
            ("b", Origin::Local),
        ] {
            db.insert(&wallpaper(id, origin), id).unwrap();
        }
        let mut live = wallpaper("live", Origin::Local);
        live.kind = WallpaperKind::Live;
        db.insert(&live, "live").unwrap();

        for id in ["a", "n", "live", "b"] {
            wallpaper_history::record(&db, id);
        }

        assert_eq!(previous_allowed_id(&db, false).as_deref(), Some("a"));
        // Hidden NSFW entries are eligible again once enabled; live items never are.
        assert_eq!(previous_allowed_id(&db, true).as_deref(), Some("n"));

        // A deleted entry or hidden NSFW-only history never gets applied.
        let empty = Db::open_in_memory().unwrap();
        wallpaper_history::record(&empty, "missing");
        wallpaper_history::record(&empty, "n");
        assert_eq!(previous_allowed_id(&empty, false), None);

        wallpaper_history::record(&empty, "gone");
        assert_eq!(previous_allowed_id(&empty, false), None);
    }
}
