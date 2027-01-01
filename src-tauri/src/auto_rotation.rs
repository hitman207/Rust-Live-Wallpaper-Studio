//! Scheduled automatic rotation of static wallpapers.

use crate::commands::{next_id, origin_is_nsfw};
use crate::db::Db;
use crate::models::{
    AutoRotationConfig, AutoRotationSource, AutoRotationState, LibraryFilter, Wallpaper,
    WallpaperKind,
};
use crate::state::AppState;
use tauri::Emitter;

const KEY: &str = "auto_rotation";
const HOUR_MS: i64 = 3_600_000;
const INTERVAL_PRESETS: [u32; 6] = [1, 6, 12, 24, 72, 168];

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn load(db: &Db) -> AutoRotationState {
    db.get_meta(KEY)
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

pub fn save(db: &Db, state: &AutoRotationState) -> Result<(), String> {
    let json = serde_json::to_string(state)
        .map_err(|e| format!("could not serialize auto rotation: {e}"))?;
    db.set_meta(KEY, &json).map_err(|e| e.to_string())
}

/// Eligible static wallpaper ids in rotation order (input order).
pub fn rotation_pool(
    items: &[Wallpaper],
    source: AutoRotationSource,
    selected_ids: &[String],
    nsfw_enabled: bool,
) -> Vec<String> {
    items
        .iter()
        .filter(|item| item.kind == WallpaperKind::Image)
        .filter(|item| nsfw_enabled || !origin_is_nsfw(item.origin))
        .filter(|item| match source {
            AutoRotationSource::Favorites => item.favorite,
            AutoRotationSource::Selected => selected_ids.contains(&item.id),
        })
        .map(|item| item.id.clone())
        .collect()
}

/// Validate `config` against the library, store the resulting state, and return it.
pub fn configure(
    db: &Db,
    config: &AutoRotationConfig,
    items: &[Wallpaper],
    nsfw_enabled: bool,
    now_ms: i64,
) -> Result<AutoRotationState, String> {
    if !INTERVAL_PRESETS.contains(&config.interval_hours) {
        return Err("Unsupported interval".to_string());
    }
    let mut selected_ids = Vec::new();
    for id in &config.selected_ids {
        if !selected_ids.contains(id) {
            selected_ids.push(id.clone());
        }
    }
    let next_change_at = if config.enabled {
        if rotation_pool(items, config.source, &selected_ids, nsfw_enabled).is_empty() {
            return Err(match config.source {
                AutoRotationSource::Favorites => {
                    "Star at least one static wallpaper to rotate from favorites."
                }
                AutoRotationSource::Selected => "Select at least one static wallpaper to rotate.",
            }
            .to_string());
        }
        Some(now_ms + i64::from(config.interval_hours) * HOUR_MS)
    } else {
        None
    };
    let previous = load(db);
    let state = AutoRotationState {
        enabled: config.enabled,
        interval_hours: config.interval_hours,
        source: config.source,
        selected_ids,
        next_change_at,
        last_changed_at: previous.last_changed_at,
    };
    save(db, &state)?;
    Ok(state)
}

/// Called periodically by the background thread. Rotates when due and emits
/// `desktop-changed` / `auto-rotation-changed`.
pub fn tick(app: &tauri::AppHandle, state: &AppState, now_ms: i64) {
    let mut current = load(&state.db);
    if !current.enabled {
        return;
    }
    let interval_ms = i64::from(current.interval_hours) * HOUR_MS;
    match current.next_change_at {
        None => current.next_change_at = Some(now_ms + interval_ms),
        Some(next) if now_ms < next => return,
        Some(_) => {
            let nsfw_enabled = state.settings.lock().unwrap().nsfw_enabled;
            let items = state.db.list(LibraryFilter::All, None);
            let pool = rotation_pool(&items, current.source, &current.selected_ids, nsfw_enabled);
            let active = state
                .db
                .get_meta("static_wallpaper_id")
                .filter(|id| !id.is_empty());
            if let Some(id) = next_id(&pool, active.as_deref()) {
                if let Ok(desktop) = crate::commands::apply_static(state, &id) {
                    let _ = app.emit("desktop-changed", &desktop);
                    current.last_changed_at = Some(now_ms);
                }
            }
            current.next_change_at = Some(now_ms + interval_ms);
        }
    }
    let _ = save(&state.db, &current);
    let _ = app.emit("auto-rotation-changed", &current);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Origin;

    fn wallpaper(id: &str, origin: Origin, favorite: bool) -> Wallpaper {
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
            favorite,
            origin,
            accent_color: None,
            source_id: Some(id.into()),
            source_url: None,
            author: None,
            license: None,
            license_url: None,
            credit_text: None,
            added_at: 1,
        }
    }

    #[test]
    fn load_missing_or_corrupt_is_default_and_roundtrips() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(load(&db), AutoRotationState::default());
        db.set_meta(KEY, "{not json").unwrap();
        assert_eq!(load(&db), AutoRotationState::default());

        let state = AutoRotationState {
            enabled: true,
            interval_hours: 6,
            source: AutoRotationSource::Selected,
            selected_ids: vec!["a".into()],
            next_change_at: Some(100),
            last_changed_at: Some(50),
        };
        save(&db, &state).unwrap();
        assert_eq!(load(&db), state);
    }

    #[test]
    fn pool_favorites_filters_kind_favorite_and_nsfw() {
        let mut live_fav = wallpaper("live", Origin::Local, true);
        live_fav.kind = WallpaperKind::Live;
        let items = vec![
            wallpaper("fav", Origin::Wallhaven, true),
            wallpaper("nonfav", Origin::Wallhaven, false),
            live_fav,
            wallpaper("nsfw", Origin::Gelbooru, true),
        ];
        assert_eq!(
            rotation_pool(&items, AutoRotationSource::Favorites, &[], false),
            vec!["fav"]
        );
        assert_eq!(
            rotation_pool(&items, AutoRotationSource::Favorites, &[], true),
            vec!["fav", "nsfw"]
        );
    }

    #[test]
    fn pool_selected_filters_static_listed_and_preserves_order() {
        let mut live = wallpaper("live", Origin::Local, true);
        live.kind = WallpaperKind::Live;
        let items = vec![
            wallpaper("a", Origin::Wallhaven, false),
            wallpaper("b", Origin::Local, false),
            live,
            wallpaper("nsfw", Origin::Danbooru, false),
        ];
        let selected = vec![
            "live".to_string(),
            "b".to_string(),
            "unknown".to_string(),
            "a".to_string(),
            "nsfw".to_string(),
        ];
        assert_eq!(
            rotation_pool(&items, AutoRotationSource::Selected, &selected, false),
            vec!["a", "b"]
        );
        assert_eq!(
            rotation_pool(&items, AutoRotationSource::Selected, &selected, true),
            vec!["a", "b", "nsfw"]
        );
    }

    #[test]
    fn configure_rejects_bad_interval_and_empty_pool() {
        let db = Db::open_in_memory().unwrap();
        let favorites = AutoRotationConfig {
            enabled: true,
            interval_hours: 24,
            source: AutoRotationSource::Favorites,
            selected_ids: vec![],
        };
        assert_eq!(
            configure(
                &db,
                &AutoRotationConfig { interval_hours: 5, ..favorites.clone() },
                &[],
                false,
                1000
            )
            .unwrap_err(),
            "Unsupported interval"
        );
        assert_eq!(
            configure(&db, &favorites, &[], false, 1000).unwrap_err(),
            "Star at least one static wallpaper to rotate from favorites."
        );
        let selected = AutoRotationConfig {
            source: AutoRotationSource::Selected,
            selected_ids: vec!["unknown".into()],
            ..favorites.clone()
        };
        assert_eq!(
            configure(&db, &selected, &[], false, 1000).unwrap_err(),
            "Select at least one static wallpaper to rotate."
        );

        // A non-favorite image is not a valid Favorites pool.
        let items = vec![wallpaper("plain", Origin::Local, false)];
        assert!(configure(&db, &favorites, &items, false, 1000).is_err());

        // Duplicate selected ids are deduplicated in order.
        let state = configure(
            &db,
            &AutoRotationConfig {
                source: AutoRotationSource::Selected,
                selected_ids: vec!["plain".into(), "plain".into()],
                ..favorites
            },
            &items,
            false,
            1000,
        )
        .unwrap();
        assert_eq!(state.selected_ids, vec!["plain"]);
    }

    #[test]
    fn configure_sets_resets_and_clears_schedule_and_preserves_last_changed() {
        let db = Db::open_in_memory().unwrap();
        let items = vec![wallpaper("a", Origin::Local, true)];
        let config = AutoRotationConfig {
            enabled: true,
            interval_hours: 6,
            source: AutoRotationSource::Favorites,
            selected_ids: vec![],
        };
        let first = configure(&db, &config, &items, false, 1_000).unwrap();
        assert_eq!(first.next_change_at, Some(1_000 + 6 * HOUR_MS));
        assert_eq!(first.last_changed_at, None);

        let mut stored = load(&db);
        stored.last_changed_at = Some(5_000);
        save(&db, &stored).unwrap();

        let second = configure(&db, &config, &items, false, 2_000).unwrap();
        assert_eq!(second.next_change_at, Some(2_000 + 6 * HOUR_MS));
        assert_eq!(second.last_changed_at, Some(5_000));

        let disabled = AutoRotationConfig { enabled: false, ..config.clone() };
        let off = configure(&db, &disabled, &[], false, 3_000).unwrap();
        assert_eq!(off.next_change_at, None);
        assert_eq!(off.last_changed_at, Some(5_000));
        assert_eq!(load(&db), off);
    }
}
