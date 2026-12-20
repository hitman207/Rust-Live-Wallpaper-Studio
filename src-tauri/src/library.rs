//! Import pipeline and library mutations. Original files are never moved or edited.

use crate::db::Db;
use crate::media_probe::{probe_live, probe_static};
use crate::models::{
    ImportReport, ImportSkip, LibraryCounts, LibraryFilter, Origin, Wallpaper, WallpaperKind,
};
use crate::paths::AppPaths;
use crate::thumbnails;
use std::path::{Path, PathBuf};
use std::process::Command;
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct ImportLimits {
    pub max_static: u64,
    pub max_live: u64,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_static: 100 * 1024 * 1024,
            max_live: 2 * 1024 * 1024 * 1024,
        }
    }
}

pub struct Library {
    pub paths: AppPaths,
    pub db: Db,
    pub limits: ImportLimits,
    emit: Box<dyn Fn() + Send + Sync>,
}

impl Library {
    pub fn new(paths: AppPaths, db: Db, emit: Box<dyn Fn() + Send + Sync>) -> Self {
        Self::with_limits(paths, db, ImportLimits::default(), emit)
    }

    pub fn with_limits(
        paths: AppPaths,
        db: Db,
        limits: ImportLimits,
        emit: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            paths,
            db,
            limits,
            emit,
        }
    }

    pub fn import_files(&self, paths: Vec<String>) -> ImportReport {
        let mut imported = Vec::new();
        let mut skipped = Vec::new();

        for raw in paths {
            let path = PathBuf::from(&raw);
            if !path.is_file() {
                skipped.push(ImportSkip {
                    path: raw,
                    reason: "File not found".to_string(),
                });
                continue;
            }
            let path = match std::fs::canonicalize(&path) {
                Ok(path) => path,
                Err(_) => {
                    skipped.push(ImportSkip {
                        path: raw,
                        reason: "File not found".to_string(),
                    });
                    continue;
                }
            };

            let extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let (kind, format, limit) = match extension.as_str() {
                "jpg" | "jpeg" => (WallpaperKind::Image, "jpg", self.limits.max_static),
                "png" => (WallpaperKind::Image, "png", self.limits.max_static),
                "webp" => (WallpaperKind::Image, "webp", self.limits.max_static),
                "bmp" => (WallpaperKind::Image, "bmp", self.limits.max_static),
                "mp4" => (WallpaperKind::Live, "mp4", self.limits.max_live),
                "webm" => (WallpaperKind::Live, "webm", self.limits.max_live),
                "gif" => (WallpaperKind::Live, "gif", self.limits.max_live),
                _ => {
                    skipped.push(ImportSkip {
                        path: raw,
                        reason: "Unsupported format".to_string(),
                    });
                    continue;
                }
            };

            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    skipped.push(ImportSkip {
                        path: raw,
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            if bytes.len() as u64 > limit {
                skipped.push(ImportSkip {
                    path: raw,
                    reason: "File is too large".to_string(),
                });
                continue;
            }

            let (width, height, duration_ms) = match kind {
                WallpaperKind::Image => match probe_static(&path) {
                    Ok(meta) => (Some(meta.width), Some(meta.height), None),
                    Err(error) => {
                        skipped.push(ImportSkip {
                            path: raw,
                            reason: error.to_string(),
                        });
                        continue;
                    }
                },
                WallpaperKind::Live => match probe_live(&path) {
                    Ok(meta) => (meta.width, meta.height, meta.duration_ms),
                    Err(error) => {
                        skipped.push(ImportSkip {
                            path: raw,
                            reason: error.to_string(),
                        });
                        continue;
                    }
                },
            };

            use sha2::{Digest, Sha256};
            let file_hash = hex::encode(Sha256::digest(&bytes));
            if self.db.find_by_hash(&file_hash).is_some() {
                skipped.push(ImportSkip {
                    path: raw,
                    reason: "Already in library".to_string(),
                });
                continue;
            }

            let id = Uuid::new_v4().to_string();
            let dir = if kind == WallpaperKind::Image {
                &self.paths.images_dir
            } else {
                &self.paths.live_dir
            };
            let part = dir.join(format!("{id}.part"));
            let dest = dir.join(format!("{id}.{format}"));
            if let Err(error) = std::fs::write(&part, &bytes) {
                skipped.push(ImportSkip {
                    path: raw,
                    reason: error.to_string(),
                });
                continue;
            }
            if let Err(error) = std::fs::rename(&part, &dest) {
                let _ = std::fs::remove_file(&part);
                skipped.push(ImportSkip {
                    path: raw,
                    reason: error.to_string(),
                });
                continue;
            }

            let thumb_path = self
                .paths
                .thumbs_dir
                .join(format!("{id}.jpg"))
                .to_string_lossy()
                .into_owned();
            let mut thumb_ok = false;
            if kind == WallpaperKind::Image {
                thumb_ok = thumbnails::generate_static(&dest, Path::new(&thumb_path), 640).is_ok();
            } else if format == "gif" {
                thumb_ok = thumbnails::generate_live_gif(&dest, Path::new(&thumb_path)).is_ok();
            }
            if !thumb_ok {
                let _ = std::fs::remove_file(&thumb_path);
            }
            let accent_color = thumbnails::accent_color(&dest);

            let title = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Untitled")
                .trim()
                .chars()
                .take(120)
                .collect::<String>();
            let title = if title.is_empty() {
                "Untitled".to_string()
            } else {
                title
            };

            let wallpaper = Wallpaper {
                id,
                kind,
                title,
                path: dest.to_string_lossy().into_owned(),
                thumb_path: if thumb_ok { Some(thumb_path) } else { None },
                file_name: path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Untitled")
                    .to_string(),
                format: format.to_string(),
                file_size: bytes.len() as u64,
                width,
                height,
                duration_ms,
                favorite: false,
                origin: Origin::Local,
                accent_color,
                source_id: None,
                source_url: None,
                author: None,
                license: None,
                license_url: None,
                credit_text: None,
                added_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64,
            };

            if let Err(error) = self.db.insert(&wallpaper, &file_hash) {
                let _ = std::fs::remove_file(&dest);
                if let Some(thumb) = &wallpaper.thumb_path {
                    let _ = std::fs::remove_file(thumb);
                }
                let reason = if self.db.find_by_hash(&file_hash).is_some() {
                    "Already in library".to_string()
                } else {
                    error.to_string()
                };
                skipped.push(ImportSkip { path: raw, reason });
                continue;
            }
            imported.push(wallpaper);
        }

        if !imported.is_empty() {
            (self.emit)();
        }
        ImportReport { imported, skipped }
    }

    pub fn list(&self, filter: LibraryFilter, search: Option<&str>) -> Vec<Wallpaper> {
        self.db.list(filter, search)
    }

    pub fn counts(&self) -> LibraryCounts {
        self.db.counts()
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<Wallpaper, String> {
        let wallpaper = self
            .db
            .set_favorite(id, favorite)
            .ok_or_else(|| "Wallpaper not found".to_string())?;
        (self.emit)();
        Ok(wallpaper)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        let wallpaper = self.db.get(id).ok_or_else(|| "Wallpaper not found".to_string())?;
        let path = PathBuf::from(&wallpaper.path);
        let managed = [
            &self.paths.images_dir,
            &self.paths.live_dir,
            &self.paths.downloads_dir,
        ]
            .iter()
            .any(|dir| path.starts_with(dir));
        if !managed {
            return Err("Refusing to delete a file outside the library".to_string());
        }
        if let Some(thumb) = &wallpaper.thumb_path {
            let thumb = PathBuf::from(thumb);
            if thumb.starts_with(&self.paths.thumbs_dir) {
                let _ = std::fs::remove_file(thumb);
            }
        }
        let _ = std::fs::remove_file(&path);
        self.db.delete(id);
        (self.emit)();
        Ok(())
    }

    pub fn reveal(&self, id: &str) -> Result<(), String> {
        let wallpaper = self.db.get(id).ok_or_else(|| "Wallpaper not found".to_string())?;
        Command::new("explorer.exe")
            .arg(format!("/select,{}", wallpaper.path))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn open_folder(&self) -> Result<(), String> {
        Command::new("explorer.exe")
            .arg(&self.paths.root)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::at(dir.path());
        paths.ensure_dirs().unwrap();
        let lib = Library::new(paths, Db::open_in_memory().unwrap(), Box::new(|| {}));
        (dir, lib)
    }

    #[test]
    fn import_copies_into_library_and_leaves_original() {
        let (_dir, lib) = setup();
        let src = fixture("sample.png");
        let original = std::fs::read(&src).unwrap();

        let report = lib.import_files(vec![src.to_string_lossy().into_owned()]);
        assert_eq!(report.imported.len(), 1, "{:?}", report.skipped);
        assert!(report.skipped.is_empty());

        let wp = &report.imported[0];
        assert_eq!(wp.kind, WallpaperKind::Image);
        assert_eq!(wp.origin, Origin::Local);
        assert_eq!(wp.title, "sample");
        assert_eq!(wp.source_id, None);
        assert_eq!(wp.format, "png");
        assert_eq!(wp.width, Some(32));
        assert_eq!(wp.height, Some(20));
        assert_eq!(wp.file_size as usize, original.len());

        assert!(src.exists(), "the original must not be moved");
        let dest = Path::new(&wp.path);
        assert!(dest.starts_with(&lib.paths.images_dir));
        assert!(dest.exists());
        assert_eq!(std::fs::read(dest).unwrap(), original);

        let thumb = Path::new(wp.thumb_path.as_deref().unwrap());
        assert!(thumb.exists());
        let accent = wp.accent_color.as_deref().unwrap();
        assert_eq!(accent.len(), 7);
        assert!(accent.starts_with('#'));
        assert!(accent[1..].chars().all(|c| c.is_ascii_hexdigit()));

        assert_eq!(lib.db.get(&wp.id), Some(wp.clone()));
    }

    #[test]
    fn import_reports_unsupported_and_missing_as_skipped() {
        let (_dir, lib) = setup();
        let scratch = tempfile::tempdir().unwrap();
        let txt = scratch.path().join("note.txt");
        std::fs::write(&txt, b"hello").unwrap();
        let html = scratch.path().join("fake.png");
        std::fs::write(&html, b"<html><body>no</body></html>").unwrap();
        let missing = scratch.path().join("gone.png");

        let report = lib.import_files(vec![
            txt.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            html.to_string_lossy().into_owned(),
        ]);
        assert!(report.imported.is_empty());
        assert_eq!(report.skipped.len(), 3, "{:?}", report.skipped);

        let reasons: Vec<&str> = report.skipped.iter().map(|s| s.reason.as_str()).collect();
        assert!(reasons.contains(&"Unsupported format"));
        assert!(reasons.contains(&"File not found"));
        assert!(reasons.iter().any(|r| r.contains("Not a valid image")));

        assert_eq!(lib.db.counts().all, 0);
        assert_eq!(std::fs::read_dir(&lib.paths.images_dir).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&lib.paths.thumbs_dir).unwrap().count(), 0);
    }

    #[test]
    fn import_detects_duplicates_by_hash_and_by_path() {
        let (_dir, lib) = setup();
        let src = fixture("sample.png");
        let path = src.to_string_lossy().into_owned();

        let first = lib.import_files(vec![path.clone()]);
        assert_eq!(first.imported.len(), 1);

        let second = lib.import_files(vec![path]);
        assert!(second.imported.is_empty());
        assert_eq!(second.skipped[0].reason, "Already in library");

        let scratch = tempfile::tempdir().unwrap();
        let renamed = scratch.path().join("renamed.png");
        std::fs::copy(&src, &renamed).unwrap();
        let third = lib.import_files(vec![renamed.to_string_lossy().into_owned()]);
        assert!(third.imported.is_empty());
        assert_eq!(third.skipped[0].reason, "Already in library");

        assert_eq!(lib.db.counts().all, 1);
        assert_eq!(std::fs::read_dir(&lib.paths.images_dir).unwrap().count(), 1);
    }

    #[test]
    fn import_live_gif_goes_to_live_dir() {
        let (_dir, lib) = setup();
        let report = lib.import_files(vec![fixture("sample.gif").to_string_lossy().into_owned()]);
        assert_eq!(report.imported.len(), 1, "{:?}", report.skipped);

        let wp = &report.imported[0];
        assert_eq!(wp.kind, WallpaperKind::Live);
        assert_eq!(wp.format, "gif");
        assert_eq!(wp.duration_ms, Some(300));
        assert!(Path::new(&wp.path).starts_with(&lib.paths.live_dir));
        assert!(Path::new(wp.thumb_path.as_deref().unwrap()).exists());
        assert_eq!(lib.db.counts().live, 1);
    }

    #[test]
    fn oversize_is_skipped_without_copying() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::at(dir.path());
        paths.ensure_dirs().unwrap();
        let limits = ImportLimits {
            max_static: 16,
            max_live: 16,
        };
        let lib = Library::with_limits(paths, Db::open_in_memory().unwrap(), limits, Box::new(|| {}));

        let report = lib.import_files(vec![fixture("sample.png").to_string_lossy().into_owned()]);
        assert!(report.imported.is_empty());
        assert_eq!(report.skipped[0].reason, "File is too large");
        assert_eq!(lib.db.counts().all, 0);
        assert_eq!(std::fs::read_dir(&lib.paths.images_dir).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&lib.paths.thumbs_dir).unwrap().count(), 0);
    }

    #[test]
    fn remove_deletes_only_managed_copy_and_thumb() {
        let (dir, lib) = setup();
        let report = lib.import_files(vec![fixture("sample.png").to_string_lossy().into_owned()]);
        let wp = report.imported[0].clone();
        let dest = PathBuf::from(&wp.path);
        let thumb = PathBuf::from(wp.thumb_path.as_deref().unwrap());
        assert!(dest.exists() && thumb.exists());

        lib.remove(&wp.id).unwrap();
        assert!(lib.db.get(&wp.id).is_none());
        assert!(!dest.exists());
        assert!(!thumb.exists());

        // A DB row whose path is outside the managed folders must be refused.
        let rogue_path = lib.paths.root.join("rogue.png");
        std::fs::write(&rogue_path, b"keep me").unwrap();
        let mut rogue = wp;
        rogue.id = "rogue".into();
        rogue.path = rogue_path.to_string_lossy().into_owned();
        rogue.thumb_path = None;
        rogue.added_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        lib.db.insert(&rogue, "rogue-hash").unwrap();

        assert!(lib.remove("rogue").is_err());
        assert_eq!(lib.db.get("rogue").map(|w| w.id), Some("rogue".to_string()));
        assert!(rogue_path.exists());
        assert_eq!(std::fs::read(&rogue_path).unwrap(), b"keep me");
        assert_eq!(dir.path(), lib.paths.root.as_path());
    }

    #[test]
    fn list_filters_and_search_delegate_to_db() {
        let (_dir, lib) = setup();
        let report = lib.import_files(vec![
            fixture("sample.png").to_string_lossy().into_owned(),
            fixture("sample.gif").to_string_lossy().into_owned(),
        ]);
        assert_eq!(report.imported.len(), 2);
        let png_id = report
            .imported
            .iter()
            .find(|w| w.format == "png")
            .unwrap()
            .id
            .clone();

        lib.set_favorite(&png_id, true).unwrap();

        assert_eq!(lib.list(LibraryFilter::All, None).len(), 2);
        assert_eq!(lib.list(LibraryFilter::Local, None).len(), 2);
        assert_eq!(lib.list(LibraryFilter::Downloaded, None).len(), 0);
        assert_eq!(lib.list(LibraryFilter::Live, None).len(), 1);
        assert_eq!(lib.list(LibraryFilter::Favorites, None).len(), 1);
        assert_eq!(lib.list(LibraryFilter::All, Some("sample")).len(), 2);
        assert!(lib.list(LibraryFilter::All, Some("nothing-matches")).is_empty());

        let counts = lib.counts();
        assert_eq!(counts.all, 2);
        assert_eq!(counts.local, 2);
        assert_eq!(counts.live, 1);
        assert_eq!(counts.favorites, 1);
    }
}
