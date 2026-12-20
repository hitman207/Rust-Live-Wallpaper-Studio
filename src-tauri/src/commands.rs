//! Tauri commands. Every command returns `Result<T, String>` with a friendly message.

use crate::models::{AppInfo, Settings};
use crate::state::AppState;
use tauri::{AppHandle, Emitter, State};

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
    app.emit("settings-changed", &settings)
        .map_err(|e| format!("could not notify settings change: {e}"))?;
    Ok(settings)
}
