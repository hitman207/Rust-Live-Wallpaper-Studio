//! Wallpaper history kept in the settings table for tray "previous" and "revert".

use crate::db::Db;

const BASELINE_KEY: &str = "wallpaper_original_path";
const HISTORY_KEY: &str = "wallpaper_history";

pub fn ensure_baseline(db: &Db, current_windows_path: Option<&str>) -> Result<(), String> {
    if matches!(current_windows_path, None | Some("")) {
        return Ok(());
    }
    if db.get_meta(BASELINE_KEY).is_some_and(|path| !path.is_empty()) {
        return Ok(());
    }
    db.set_meta(BASELINE_KEY, current_windows_path.unwrap())
        .map_err(|error| error.to_string())
}

pub fn baseline(db: &Db) -> Option<String> {
    db.get_meta(BASELINE_KEY).filter(|path| !path.is_empty())
}

pub fn record(db: &Db, wallpaper_id: &str) {
    let mut history = list(db);
    if history.last().map(String::as_str) == Some(wallpaper_id) {
        return;
    }
    history.push(wallpaper_id.to_string());
    if history.len() > 20 {
        history.drain(..history.len() - 20);
    }
    if let Ok(json) = serde_json::to_string(&history) {
        let _ = db.set_meta(HISTORY_KEY, &json);
    }
}

pub fn list(db: &Db) -> Vec<String> {
    db.get_meta(HISTORY_KEY)
        .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
        .unwrap_or_default()
}

pub fn previous(db: &Db) -> Option<String> {
    let history = list(db);
    if history.len() < 2 {
        return None;
    }
    history.get(history.len() - 2).cloned()
}

pub fn clear(db: &Db) {
    let _ = db.set_meta(HISTORY_KEY, "[]");
    let _ = db.set_meta(BASELINE_KEY, "");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_baseline_sets_once_and_ignores_empty() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(baseline(&db), None);

        ensure_baseline(&db, None).unwrap();
        ensure_baseline(&db, Some("")).unwrap();
        assert_eq!(baseline(&db), None, "empty input must not store a baseline");

        ensure_baseline(&db, Some(r"C:\Users\me\wallpaper.jpg")).unwrap();
        assert_eq!(baseline(&db).as_deref(), Some(r"C:\Users\me\wallpaper.jpg"));

        ensure_baseline(&db, Some(r"C:\other.jpg")).unwrap();
        assert_eq!(
            baseline(&db).as_deref(),
            Some(r"C:\Users\me\wallpaper.jpg"),
            "baseline is first-ever only"
        );

        // An empty stored value counts as absent.
        let empty = Db::open_in_memory().unwrap();
        empty.set_meta("wallpaper_original_path", "").unwrap();
        ensure_baseline(&empty, Some(r"C:\filled.jpg")).unwrap();
        assert_eq!(baseline(&empty).as_deref(), Some(r"C:\filled.jpg"));
    }

    #[test]
    fn record_keeps_order_and_caps_at_twenty() {
        let db = Db::open_in_memory().unwrap();
        record(&db, "a");
        record(&db, "b");
        record(&db, "c");
        assert_eq!(list(&db), vec!["a", "b", "c"]);

        for i in 0..25 {
            record(&db, &format!("id-{i}"));
        }
        let history = list(&db);
        assert_eq!(history.len(), 20);
        assert_eq!(history.last().unwrap(), "id-24");
        assert_eq!(history.first().unwrap(), "id-5");
    }

    #[test]
    fn record_skips_only_the_most_recent_duplicate() {
        let db = Db::open_in_memory().unwrap();
        record(&db, "a");
        record(&db, "a");
        assert_eq!(list(&db), vec!["a"]);

        record(&db, "b");
        record(&db, "a");
        assert_eq!(list(&db), vec!["a", "b", "a"]);
    }

    #[test]
    fn previous_is_second_to_last() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(previous(&db), None);
        record(&db, "a");
        assert_eq!(previous(&db), None);
        record(&db, "b");
        assert_eq!(previous(&db).as_deref(), Some("a"));
    }

    #[test]
    fn clear_empties_history_and_baseline() {
        let db = Db::open_in_memory().unwrap();
        ensure_baseline(&db, Some(r"C:\orig.jpg")).unwrap();
        record(&db, "a");
        record(&db, "b");

        clear(&db);
        assert_eq!(list(&db), Vec::<String>::new());
        assert_eq!(baseline(&db), None);

        // History still usable after a clear.
        record(&db, "c");
        assert_eq!(list(&db), vec!["c"]);
    }

    #[test]
    fn corrupt_json_is_tolerated() {
        let db = Db::open_in_memory().unwrap();
        db.set_meta("wallpaper_history", "{not json").unwrap();
        assert_eq!(list(&db), Vec::<String>::new());
        assert_eq!(previous(&db), None);

        record(&db, "fresh");
        assert_eq!(list(&db), vec!["fresh"]);

        db.set_meta("wallpaper_history", "\"a string\"").unwrap();
        assert_eq!(list(&db), Vec::<String>::new());
    }
}
