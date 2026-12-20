//! Apply static wallpapers with Windows `IDesktopWallpaper` and prepare sources
//! in a format Windows accepts (WebP must be converted to a cached JPEG).
//!
//! The COM-facing helpers are `#[cfg(windows)]`. Callers should invoke
//! `set_desktop_wallpaper` / `current_desktop_wallpaper` from a blocking thread
//! (for example `tokio::task::spawn_blocking`) so the COM apartment never runs
//! on an async runtime worker.

use std::path::{Path, PathBuf};

/// Normalize a wallpaper path so two spellings of the same Windows path compare
/// equal: lowercase, forward slashes folded to backslashes, and the extended
/// `\\?\` prefix removed.
pub fn normalize_wallpaper_path(path: &str) -> String {
    let trimmed = path.strip_prefix(r"\\?\").unwrap_or(path);
    trimmed.replace('/', "\\").to_lowercase()
}

/// Return a path Windows can use as a static wallpaper.
///
/// JPG/JPEG/PNG/BMP are used as-is. WebP is decoded and re-encoded as JPEG at
/// quality 92 into `{desktop_cache_dir}/{id}.jpg`; the managed original is
/// never modified.
pub fn prepare_static_source(
    id: &str,
    src: &Path,
    format: &str,
    desktop_cache_dir: &Path,
) -> Result<PathBuf, String> {
    if !format.eq_ignore_ascii_case("webp") {
        return Ok(src.to_path_buf());
    }
    std::fs::create_dir_all(desktop_cache_dir)
        .map_err(|e| format!("could not create desktop cache: {e}"))?;
    let out = desktop_cache_dir.join(format!("{id}.jpg"));
    let image = image::open(src).map_err(|e| format!("could not decode WebP: {e}"))?;
    let mut bytes = Vec::new();
    use image::ImageEncoder;
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
    encoder
        .encode(image.as_bytes(), image.width(), image.height(), image.color().into())
        .map_err(|e| format!("could not encode JPEG: {e}"))?;
    std::fs::write(&out, bytes).map_err(|e| format!("could not write cached wallpaper: {e}"))?;
    Ok(out)
}

/// Apply `path` to all monitors in Fill mode.
pub fn set_desktop_wallpaper(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{
            DesktopWallpaper, IDesktopWallpaper, DWPOS_FILL,
        };
        use windows::core::PCWSTR;

        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = (|| -> windows::core::Result<()> {
                let wallpaper: IDesktopWallpaper =
                    CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
                wallpaper.SetWallpaper(PCWSTR::null(), PCWSTR(wide.as_ptr()))?;
                wallpaper.SetPosition(DWPOS_FILL)
            })();
            if initialized {
                CoUninitialize();
            }
            result.map_err(|e| {
                format!("Windows could not update the desktop wallpaper (HRESULT 0x{:08X}).", e.code().0 as u32)
            })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

/// Read the current desktop wallpaper path, or `None` when empty/unavailable.
pub fn current_desktop_wallpaper() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
        use windows::core::PCWSTR;

        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = (|| -> windows::core::Result<Option<String>> {
                let wallpaper: IDesktopWallpaper =
                    CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
                let raw = wallpaper.GetWallpaper(PCWSTR::null())?;
                if raw.0.is_null() {
                    return Ok(None);
                }
                let text = raw.to_string()?;
                CoTaskMemFree(Some(raw.0 as *const std::ffi::c_void));
                Ok(if text.is_empty() { None } else { Some(text) })
            })();
            if initialized {
                CoUninitialize();
            }
            result.map_err(|e| {
                format!("Windows could not read the desktop wallpaper (HRESULT 0x{:08X}).", e.code().0 as u32)
            })
        }
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn normalizes_paths_for_comparison() {
        assert_eq!(
            normalize_wallpaper_path("C:/Pictures/Wallpaper Studio/Images/A.PNG"),
            normalize_wallpaper_path(r"c:\pictures\wallpaper studio\images\a.png")
        );
        assert_eq!(
            normalize_wallpaper_path(r"\\?\C:\x"),
            normalize_wallpaper_path(r"C:\x")
        );
    }

    #[test]
    fn prepare_static_source_returns_original_for_png_and_jpg() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        let jpg = dir.path().join("a.JPG");
        fs::write(&png, b"not decoded here").unwrap();
        fs::write(&jpg, b"not decoded here").unwrap();
        let cache = dir.path().join("desktop");

        assert_eq!(prepare_static_source("id", &png, "png", &cache).unwrap(), png);
        assert_eq!(prepare_static_source("id", &jpg, "jpg", &cache).unwrap(), jpg);
        assert_eq!(prepare_static_source("id", &jpg, "JPEG", &cache).unwrap(), jpg);
    }

    #[test]
    fn prepare_static_source_converts_webp_to_cached_jpeg() {
        use image::codecs::webp::WebPEncoder;
        use image::{DynamicImage, ImageEncoder};

        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source.webp");
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 32, |x, y| {
            image::Rgb([(x * 4) as u8, (y * 8) as u8, 128])
        }));
        let mut encoded = Vec::new();
        let mut encoder = WebPEncoder::new_lossless(&mut encoded);
        encoder
            .encode(img.as_bytes(), img.width(), img.height(), img.color().into())
            .unwrap();
        fs::write(&src, &encoded).unwrap();
        let original = fs::read(&src).unwrap();

        let cache = dir.path().join("desktop");
        let out = prepare_static_source("wp-123", &src, "webp", &cache).unwrap();

        assert_eq!(out, cache.join("wp-123.jpg"));
        let decoded = image::open(&out).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 32));
        assert_eq!(
            image::guess_format(&fs::read(&out).unwrap()).unwrap(),
            image::ImageFormat::Jpeg
        );
        // Original WebP in the library is untouched.
        assert_eq!(fs::read(&src).unwrap(), original);
    }
}
