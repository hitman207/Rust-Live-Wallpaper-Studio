//! User preferences, persisted as JSON in the `settings` table.

use crate::db::Db;
use crate::error::AppError;
use crate::models::Settings;

const KEY: &str = "app_settings";

impl Settings {
    pub fn load(db: &Db) -> Result<Self, AppError> {
        match db.get_meta(KEY) {
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| AppError::msg(format!("stored settings are invalid: {e}"))),
            None => Ok(Settings::default()),
        }
    }

    pub fn save(&self, db: &Db) -> Result<(), AppError> {
        let json = serde_json::to_string(self)
            .map_err(|e| AppError::msg(format!("could not serialize settings: {e}")))?;
        db.set_meta(KEY, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Accent, Appearance, Layout};

    #[test]
    fn settings_defaults_and_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(Settings::load(&db).unwrap(), Settings::default());

        let changed = Settings {
            appearance: Appearance::MoodboardDark,
            pause_on_fullscreen: false,
            pause_on_battery: true,
            nsfw_enabled: true,
            accent: Some(Accent::Ocean),
            layout: Layout::Sidebar,
            launch_on_startup: true,
        };
        changed.save(&db).unwrap();
        assert_eq!(Settings::load(&db).unwrap(), changed);

        let old = r#"{"appearance":"moodboard","pauseOnFullscreen":false,"pauseOnBattery":true}"#;
        db.set_meta(KEY, old).unwrap();
        let loaded = Settings::load(&db).unwrap();
        assert!(!loaded.nsfw_enabled);
        assert_eq!(loaded.accent, None);
        assert_eq!(loaded.layout, Layout::Moodboard);
        assert!(!loaded.launch_on_startup);
        assert_eq!(loaded.appearance, Appearance::Moodboard);

        let bad = r#"{"appearance":"neon","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        assert!(serde_json::from_str::<Settings>(bad).is_err());
    }
}
