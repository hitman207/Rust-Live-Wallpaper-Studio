//! Process-wide state shared by all Tauri commands.

use crate::db::Db;
use crate::error::AppError;
use crate::models::Settings;
use crate::paths::AppPaths;
use std::sync::Mutex;
use std::time::Duration;

pub struct AppState {
    pub paths: AppPaths,
    pub db: Db,
    pub settings: Mutex<Settings>,
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(paths: AppPaths, db: Db, settings: Settings) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .user_agent("WallpaperStudio/0.1 (personal desktop wallpaper app)")
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::msg(format!("could not create HTTP client: {e}")))?;

        Ok(Self {
            paths,
            db,
            settings: Mutex::new(settings),
            http,
        })
    }
}
