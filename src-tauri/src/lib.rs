pub mod commands;
pub mod db;
pub mod error;
pub mod models;
pub mod paths;
pub mod settings;
pub mod state;

use crate::commands::{get_app_info, get_settings, update_settings};
use crate::db::Db;
use crate::models::Settings;
use crate::paths::AppPaths;
use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::discover().expect("could not locate application folders");
    paths.ensure_dirs().expect("could not create application folders");
    let db = Db::open(&paths.db_path).expect("could not open the library database");
    let settings = Settings::load(&db).expect("could not load settings");
    let state = AppState::new(paths, db, settings).expect("could not build application state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_settings,
            update_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
