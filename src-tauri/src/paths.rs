//! Filesystem layout for the app. All locations are absolute.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct AppPaths {
    /// Library root: `<Pictures>\Wallpaper Studio`.
    pub root: PathBuf,
    /// Managed static wallpapers: `<root>\Images`.
    pub images_dir: PathBuf,
    /// Managed live wallpapers: `<root>\Live`.
    pub live_dir: PathBuf,
    /// Downloaded wallpapers: `<root>\Downloads` (or an existing download folder).
    pub downloads_dir: PathBuf,
    /// Generated thumbnails.
    pub thumbs_dir: PathBuf,
    /// SQLite database file.
    pub db_path: PathBuf,
    /// WebView2 user-data folder used by the live wallpaper host.
    pub live_host_dir: PathBuf,
}

impl AppPaths {
    /// Discover the real Windows layout from the user's known folders.
    pub fn discover() -> Result<Self, String> {
        #[cfg(windows)]
        {
            use windows::Win32::UI::Shell::{
                FOLDERID_LocalAppData, FOLDERID_Pictures, FOLDERID_RoamingAppData,
            };

            let pictures = known_folder(&FOLDERID_Pictures)?;
            let roaming = known_folder(&FOLDERID_RoamingAppData)?;
            let local = known_folder(&FOLDERID_LocalAppData)?;

            let root = pictures.join("Wallpaper Studio");
            let app_data = roaming.join("Wallpaper Studio");
            let cache = local.join("Wallpaper Studio").join("cache");

            Ok(Self {
                images_dir: root.join("Images"),
                live_dir: root.join("Live"),
                downloads_dir: choose_downloads_dir(&root),
                thumbs_dir: cache.join("thumbs"),
                db_path: app_data.join("wallpaper-studio.db"),
                live_host_dir: local.join("Wallpaper Studio").join("live-webview"),
                root,
            })
        }

        #[cfg(not(windows))]
        {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let root = home.join("Pictures").join("Wallpaper Studio");
            let app_data = home.join(".config").join("Wallpaper Studio");
            let cache = home.join(".cache").join("Wallpaper Studio");
            Ok(Self {
                images_dir: root.join("Images"),
                live_dir: root.join("Live"),
                downloads_dir: choose_downloads_dir(&root),
                thumbs_dir: cache.join("thumbs"),
                db_path: app_data.join("wallpaper-studio.db"),
                live_host_dir: cache.join("live-webview"),
                root,
            })
        }
    }

    /// The user's Desktop folder, used for the app shortcut.
    pub fn desktop_dir() -> Result<PathBuf, String> {
        #[cfg(windows)]
        {
            use windows::Win32::UI::Shell::FOLDERID_Desktop;
            known_folder(&FOLDERID_Desktop)
        }
        #[cfg(not(windows))]
        {
            Ok(std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Desktop"))
        }
    }

    /// Build a layout entirely under `root`, used by tests and portable setups.
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            images_dir: root.join("Images"),
            live_dir: root.join("Live"),
            downloads_dir: choose_downloads_dir(root),
            thumbs_dir: root.join("cache").join("thumbs"),
            db_path: root.join("wallpaper-studio.db"),
            live_host_dir: root.join("cache").join("live-webview"),
        }
    }

    /// Create every directory the app writes into. The DB parent is included.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for dir in [
            &self.root,
            &self.images_dir,
            &self.live_dir,
            &self.downloads_dir,
            &self.thumbs_dir,
            &self.live_host_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        if let Some(parent) = self.db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(())
    }
}

/// Downloaded wallpapers live in a dedicated folder under the app root. An
/// existing folder with a recognised name is reused instead of creating a
/// second one.
pub(crate) fn choose_downloads_dir(root: &Path) -> PathBuf {
    const NAMES: [&str; 3] = ["Downloads", "Downloaded", "Saved"];
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.path().is_dir()
                && NAMES.iter().any(|candidate| name.eq_ignore_ascii_case(candidate))
            {
                return entry.path();
            }
        }
    }
    root.join("Downloads")
}

#[cfg(windows)]
fn known_folder(id: &windows::core::GUID) -> Result<PathBuf, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    // SAFETY: SHGetKnownFolderPath returns a CoTaskMem-allocated string that we
    // copy into a Rust String and immediately free with CoTaskMemFree.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("could not resolve Windows folder: {e}"))?;
        let text = raw
            .to_string()
            .map_err(|e| format!("could not read Windows folder path: {e}"))?;
        CoTaskMemFree(Some(raw.0 as *const std::ffi::c_void));
        Ok(PathBuf::from(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_builds_expected_layout() {
        let root = Path::new("C:\\libs\\Wallpaper Studio");
        let paths = AppPaths::at(root);
        assert_eq!(paths.root, root);
        assert_eq!(paths.images_dir, root.join("Images"));
        assert_eq!(paths.live_dir, root.join("Live"));
        assert_eq!(paths.thumbs_dir, root.join("cache").join("thumbs"));
        assert_eq!(paths.db_path, root.join("wallpaper-studio.db"));
    }

    #[test]
    fn downloads_dir_defaults_to_downloads() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(choose_downloads_dir(dir.path()), dir.path().join("Downloads"));
    }

    #[test]
    fn downloads_dir_reuses_an_existing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("downloaded");
        std::fs::create_dir(&existing).unwrap();
        assert_eq!(choose_downloads_dir(dir.path()), existing);
    }

    #[test]
    fn ensure_dirs_creates_all_folders() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::at(dir.path());
        paths.ensure_dirs().unwrap();
        assert!(paths.images_dir.is_dir());
        assert!(paths.live_dir.is_dir());
        assert!(paths.thumbs_dir.is_dir());
        assert!(paths.live_host_dir.is_dir());
        assert!(paths.downloads_dir.is_dir());
        assert!(paths.db_path.parent().unwrap().is_dir());
    }
}
