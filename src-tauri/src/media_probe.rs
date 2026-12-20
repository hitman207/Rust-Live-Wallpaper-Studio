//! Content-based media probing. File extensions are never trusted here.

use crate::error::AppError;
use image::GenericImageView;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageMeta {
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveMeta {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub format: &'static str,
}

pub fn probe_static(path: &Path) -> Result<ImageMeta, AppError> {
    let bytes = std::fs::read(path)?;
    let format = image::guess_format(&bytes)
        .map_err(|_| AppError::msg("Not a valid image file"))?;
    let name = match format {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        image::ImageFormat::WebP => "webp",
        image::ImageFormat::Bmp => "bmp",
        _ => return Err(AppError::msg("Unsupported static image format")),
    };
    let (width, height) = image::load_from_memory_with_format(&bytes, format)
        .map_err(|_| AppError::msg("Not a valid image file"))?
        .dimensions();
    Ok(ImageMeta {
        width,
        height,
        format: name,
    })
}

pub fn probe_live(path: &Path) -> Result<LiveMeta, AppError> {
    let bytes = std::fs::read(path)?;

    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options
            .read_info(bytes.as_slice())
            .map_err(|_| AppError::msg("Not a valid GIF file"))?;
        let width = decoder.width() as u32;
        let height = decoder.height() as u32;
        let mut duration_ms = 0u64;
        while let Some(frame) = decoder
            .read_next_frame()
            .map_err(|_| AppError::msg("Not a valid GIF file"))?
        {
            duration_ms = duration_ms.saturating_add(frame.delay as u64 * 10);
        }
        return Ok(LiveMeta {
            width: Some(width),
            height: Some(height),
            duration_ms: Some(duration_ms),
            format: "gif",
        });
    }

    const MP4_BRANDS: [&[u8; 4]; 6] = [b"isom", b"mp42", b"avc1", b"M4V ", b"mp41", b"qt  "];
    if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && MP4_BRANDS.iter().any(|brand| &bytes[8..12] == *brand)
    {
        return Ok(LiveMeta {
            width: None,
            height: None,
            duration_ms: None,
            format: "mp4",
        });
    }

    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
        && bytes.windows(4).take(64).any(|window| window == b"webm")
    {
        return Ok(LiveMeta {
            width: None,
            height: None,
            duration_ms: None,
            format: "webm",
        });
    }

    Err(AppError::msg("Not a valid live wallpaper file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    #[test]
    fn probe_static_accepts_png_and_rejects_text_file() {
        let meta = probe_static(&fixture("sample.png")).unwrap();
        assert_eq!((meta.width, meta.height), (32, 20));
        assert_eq!(meta.format, "png");

        let dir = tempfile::tempdir().unwrap();
        let html = dir.path().join("fake.png");
        std::fs::write(&html, b"<html><body>not an image</body></html>").unwrap();
        assert!(probe_static(&html).is_err());
    }

    #[test]
    fn probe_live_rejects_renamed_text_and_accepts_gif() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("fake.mp4");
        std::fs::write(&fake, b"this is definitely not a video").unwrap();
        assert!(probe_live(&fake).is_err());

        let gif = probe_live(&fixture("sample.gif")).unwrap();
        assert_eq!(gif.format, "gif");
        assert_eq!(gif.width, Some(16));
        assert_eq!(gif.height, Some(16));
        assert_eq!(gif.duration_ms, Some(300));

        let mp4 = probe_live(&fixture("sample_mp4_header.bin")).unwrap();
        assert_eq!(mp4.format, "mp4");
        assert!(mp4.width.is_none());
    }
}
