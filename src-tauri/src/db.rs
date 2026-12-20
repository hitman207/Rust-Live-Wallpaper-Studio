//! Thread-safe SQLite store for the wallpaper library and key/value settings.

use crate::error::AppError;
use crate::models::{LibraryCounts, LibraryFilter, Origin, Wallpaper, WallpaperKind};
use rusqlite::{Connection, Row};
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

fn parsed<T: FromStr>(row: &Row<'_>, column: &str) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    text.parse()
        .map_err(|_| rusqlite::Error::InvalidColumnName(column.to_string()))
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Wallpaper> {
    Ok(Wallpaper {
        id: row.get("id")?,
        kind: parsed(row, "kind")?,
        title: row.get("title")?,
        path: row.get("path")?,
        thumb_path: row.get("thumb_path")?,
        file_name: row.get("file_name")?,
        format: row.get("format")?,
        file_size: row.get("file_size")?,
        width: row.get("width")?,
        height: row.get("height")?,
        duration_ms: row.get("duration_ms")?,
        favorite: row.get::<_, i64>("favorite")? != 0,
        origin: parsed(row, "origin")?,
        accent_color: row.get("accent_color")?,
        source_id: row.get("source_id")?,
        source_url: row.get("source_url")?,
        author: row.get("author")?,
        license: row.get("license")?,
        license_url: row.get("license_url")?,
        credit_text: row.get("credit_text")?,
        added_at: row.get("added_at")?,
    })
}

const COLUMNS: &str = "id, kind, title, path, thumb_path, file_name, format, file_size, \
    width, height, duration_ms, favorite, origin, accent_color, source_id, source_url, \
    author, license, license_url, credit_text, added_at";

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let db = Self {
            conn: Arc::new(Mutex::new(Connection::open(path)?)),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        let db = Self {
            conn: Arc::new(Mutex::new(Connection::open_in_memory()?)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), AppError> {
        let conn = self.conn.lock().unwrap();
        let version: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            conn.execute_batch(
                "PRAGMA user_version = 1;
                 CREATE TABLE IF NOT EXISTS wallpapers (
                   id TEXT PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL,
                   path TEXT NOT NULL UNIQUE, thumb_path TEXT, file_name TEXT NOT NULL,
                   format TEXT NOT NULL, file_size INTEGER NOT NULL, width INTEGER,
                   height INTEGER, duration_ms INTEGER, favorite INTEGER NOT NULL DEFAULT 0,
                   origin TEXT NOT NULL, accent_color TEXT, source_id TEXT, source_url TEXT,
                   author TEXT, license TEXT, license_url TEXT, credit_text TEXT,
                   added_at INTEGER NOT NULL, file_hash TEXT NOT NULL,
                   UNIQUE(origin, source_id)
                 );
                 CREATE INDEX IF NOT EXISTS idx_wallpapers_hash ON wallpapers(file_hash);
                 CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
            )?;
        }
        Ok(())
    }

    pub fn insert(&self, wallpaper: &Wallpaper, file_hash: &str) -> Result<(), AppError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO wallpapers (id, kind, title, path, thumb_path, file_name, format,
             file_size, width, height, duration_ms, favorite, origin, accent_color,
             source_id, source_url, author, license, license_url, credit_text, added_at,
             file_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
             ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
            rusqlite::params![
                wallpaper.id,
                wallpaper.kind.to_string(),
                wallpaper.title,
                wallpaper.path,
                wallpaper.thumb_path,
                wallpaper.file_name,
                wallpaper.format,
                wallpaper.file_size,
                wallpaper.width,
                wallpaper.height,
                wallpaper.duration_ms,
                wallpaper.favorite as i64,
                wallpaper.origin.to_string(),
                wallpaper.accent_color,
                wallpaper.source_id,
                wallpaper.source_url,
                wallpaper.author,
                wallpaper.license,
                wallpaper.license_url,
                wallpaper.credit_text,
                wallpaper.added_at,
                file_hash,
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Wallpaper> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!("SELECT {COLUMNS} FROM wallpapers WHERE id = ?1"),
            [id],
            from_row,
        )
        .ok()
    }

    pub fn find_by_hash(&self, file_hash: &str) -> Option<Wallpaper> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!("SELECT {COLUMNS} FROM wallpapers WHERE file_hash = ?1 ORDER BY added_at DESC"),
            [file_hash],
            from_row,
        )
        .ok()
    }

    pub fn find_by_source(&self, origin: &Origin, source_id: &str) -> Option<Wallpaper> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!("SELECT {COLUMNS} FROM wallpapers WHERE origin = ?1 AND source_id = ?2"),
            rusqlite::params![origin.to_string(), source_id],
            from_row,
        )
        .ok()
    }

    pub fn list(&self, filter: LibraryFilter, search: Option<&str>) -> Vec<Wallpaper> {
        let mut sql = format!("SELECT {COLUMNS} FROM wallpapers WHERE 1 = 1");
        match filter {
            LibraryFilter::All => {}
            LibraryFilter::Local => sql.push_str(" AND origin = 'local'"),
            LibraryFilter::Downloaded => sql.push_str(" AND origin != 'local'"),
            LibraryFilter::Favorites => sql.push_str(" AND favorite = 1"),
            LibraryFilter::Live => sql.push_str(" AND kind = 'live'"),
        }
        let pattern = search
            .filter(|text| !text.trim().is_empty())
            .map(|text| format!("%{}%", escape_like(text)));
        if pattern.is_some() {
            sql.push_str(" AND title LIKE ?1 ESCAPE '\\' COLLATE NOCASE");
        }
        sql.push_str(" ORDER BY added_at DESC");

        let conn = self.conn.lock().unwrap();
        let mut statement = match conn.prepare(&sql) {
            Ok(statement) => statement,
            Err(_) => return Vec::new(),
        };
        let rows = if let Some(pattern) = pattern {
            statement.query_map([pattern], from_row)
        } else {
            statement.query_map([], from_row)
        };
        match rows {
            Ok(rows) => rows.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn counts(&self) -> LibraryCounts {
        let conn = self.conn.lock().unwrap();
        let count = |sql: &str| -> u32 {
            conn.query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap_or(0) as u32
        };
        LibraryCounts {
            all: count("SELECT COUNT(*) FROM wallpapers"),
            local: count("SELECT COUNT(*) FROM wallpapers WHERE origin = 'local'"),
            downloaded: count("SELECT COUNT(*) FROM wallpapers WHERE origin != 'local'"),
            favorites: count("SELECT COUNT(*) FROM wallpapers WHERE favorite = 1"),
            live: count("SELECT COUNT(*) FROM wallpapers WHERE kind = 'live'"),
        }
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> Option<Wallpaper> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE wallpapers SET favorite = ?2 WHERE id = ?1",
            rusqlite::params![id, favorite as i64],
        );
        if changed.ok()? == 0 {
            return None;
        }
        conn.query_row(
            &format!("SELECT {COLUMNS} FROM wallpapers WHERE id = ?1"),
            [id],
            from_row,
        )
        .ok()
    }

    pub fn delete(&self, id: &str) -> Option<Wallpaper> {
        let conn = self.conn.lock().unwrap();
        let item = conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM wallpapers WHERE id = ?1"),
                [id],
                from_row,
            )
            .ok()?;
        conn.execute("DELETE FROM wallpapers WHERE id = ?1", [id]).ok()?;
        Some(item)
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0))
            .ok()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), AppError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(
        id: &str,
        title: &str,
        kind: WallpaperKind,
        origin: Origin,
        favorite: bool,
        source_id: Option<&str>,
        added_at: i64,
    ) -> Wallpaper {
        Wallpaper {
            id: id.to_string(),
            kind,
            title: title.to_string(),
            path: format!("C:\\lib\\{id}.png"),
            thumb_path: None,
            file_name: format!("{id}.png"),
            format: "png".to_string(),
            file_size: 1234,
            width: Some(1920),
            height: Some(1080),
            duration_ms: None,
            favorite,
            origin,
            accent_color: None,
            source_id: source_id.map(str::to_string),
            source_url: None,
            author: None,
            license: None,
            license_url: None,
            credit_text: None,
            added_at,
        }
    }

    #[test]
    fn roundtrips_wallpaper() {
        let db = Db::open_in_memory().unwrap();
        let item = wp(
            "img-1",
            "Blue Moon",
            WallpaperKind::Image,
            Origin::Local,
            false,
            None,
            100,
        );

        db.insert(&item, "hash-1").unwrap();
        assert_eq!(db.get("img-1"), Some(item.clone()));
        assert_eq!(db.list(LibraryFilter::All, None), vec![item]);
    }

    #[test]
    fn unique_source_rejects_duplicate() {
        let db = Db::open_in_memory().unwrap();
        let first = wp(
            "wh-1",
            "First",
            WallpaperKind::Image,
            Origin::Wallhaven,
            false,
            Some("remote-1"),
            1,
        );
        let duplicate = wp(
            "wh-2",
            "Second",
            WallpaperKind::Image,
            Origin::Wallhaven,
            false,
            Some("remote-1"),
            2,
        );
        db.insert(&first, "hash-a").unwrap();
        assert!(db.insert(&duplicate, "hash-b").is_err());

        // Local rows have no source id and must not collide with each other.
        let local_a = wp("l-1", "A", WallpaperKind::Image, Origin::Local, false, None, 3);
        let local_b = wp("l-2", "B", WallpaperKind::Image, Origin::Local, false, None, 4);
        db.insert(&local_a, "hash-c").unwrap();
        db.insert(&local_b, "hash-d").unwrap();
    }

    #[test]
    fn filters_work() {
        let db = Db::open_in_memory().unwrap();
        db.insert(
            &wp("local", "Local pic", WallpaperKind::Image, Origin::Local, false, None, 1),
            "h1",
        )
        .unwrap();
        db.insert(
            &wp("remote", "Remote pic", WallpaperKind::Image, Origin::Wallhaven, false, Some("r1"), 2),
            "h2",
        )
        .unwrap();
        db.insert(
            &wp("fav", "Fav pic", WallpaperKind::Image, Origin::Local, true, None, 3),
            "h3",
        )
        .unwrap();
        db.insert(
            &wp("live", "Live vid", WallpaperKind::Live, Origin::Local, false, None, 4),
            "h4",
        )
        .unwrap();

        assert_eq!(db.counts(), LibraryCounts {
            all: 4,
            local: 3,
            downloaded: 1,
            favorites: 1,
            live: 1,
        });

        let ids = |filter| -> Vec<String> {
            db.list(filter, None).into_iter().map(|w| w.id).collect()
        };
        assert_eq!(ids(LibraryFilter::All).len(), 4);
        // The plan fixes ordering as added_at DESC.
        assert_eq!(ids(LibraryFilter::Local), vec!["live", "fav", "local"]);
        assert_eq!(ids(LibraryFilter::Downloaded), vec!["remote"]);
        assert_eq!(ids(LibraryFilter::Favorites), vec!["fav"]);
        assert_eq!(ids(LibraryFilter::Live), vec!["live"]);
    }

    #[test]
    fn search_matches_title_case_insensitive_and_escapes_wildcards() {
        let db = Db::open_in_memory().unwrap();
        db.insert(
            &wp("moon", "Blue Moon", WallpaperKind::Image, Origin::Local, false, None, 1),
            "h1",
        )
        .unwrap();
        db.insert(
            &wp("sun", "Bright Sun", WallpaperKind::Image, Origin::Local, false, None, 2),
            "h2",
        )
        .unwrap();

        let found = db.list(LibraryFilter::All, Some("moon"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "moon");
        assert_eq!(db.list(LibraryFilter::All, Some("MOON")).len(), 1);

        // A literal '%' must not act as a wildcard.
        let literal = db.list(LibraryFilter::All, Some("%"));
        assert!(literal.is_empty(), "a literal % must not match every row");
    }

    #[test]
    fn remove_deletes_row() {
        let db = Db::open_in_memory().unwrap();
        let item = wp("gone", "Gone", WallpaperKind::Image, Origin::Local, false, None, 1);
        db.insert(&item, "h1").unwrap();
        assert_eq!(db.delete("gone"), Some(item));
        assert_eq!(db.get("gone"), None);
    }

    #[test]
    fn meta_roundtrips() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.get_meta("static_wallpaper_id"), None);
        db.set_meta("static_wallpaper_id", "img-9").unwrap();
        assert_eq!(db.get_meta("static_wallpaper_id").as_deref(), Some("img-9"));
    }
}
