//! Generated JPEG thumbnails and accent colours. Failures are non-fatal to imports.

use crate::error::AppError;
use std::path::Path;

pub fn generate_static(src: &Path, dst: &Path, max_edge: u32) -> Result<(), AppError> {
    let img = image::open(src)
        .map_err(|e| AppError::msg(format!("could not read image: {e}")))?;
    img.thumbnail(max_edge, max_edge)
        .save_with_format(dst, image::ImageFormat::Jpeg)
        .map_err(|e| AppError::msg(format!("could not write thumbnail: {e}")))?;
    Ok(())
}

pub fn generate_live_gif(src: &Path, dst: &Path) -> Result<(), AppError> {
    // The image crate exposes the first frame of an animated GIF.
    generate_static(src, dst, 640)
}

pub fn accent_color(src: &Path) -> Option<String> {
    let img = image::open(src).ok()?;
    let pixel = img
        .resize_exact(1, 1, image::imageops::FilterType::Triangle)
        .to_rgba8()
        .get_pixel(0, 0)
        .0;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        pixel[0], pixel[1], pixel[2]
    ))
}
