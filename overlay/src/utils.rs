//! Common utility functions for overlay rendering
//!
//! These are shared across different overlay types.
//! Number formatting is delegated to `baras_types::formatting` for consistency.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tiny_skia::Color;

use crate::icons::IconData;

// Re-export formatting functions from baras-types for convenience
pub use baras_types::formatting;

/// Convert [u8; 4] RGBA array to tiny_skia Color
#[inline]
pub fn color_from_rgba(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
}

/// `part` of `total` as 0.0 to 1.0, None without a total
pub fn share_of(part: f32, total: f32) -> Option<f32> {
    (total > 0.0).then(|| (part / total).clamp(0.0, 1.0))
}

/// Time left for "did anything change" checks: equal values look the same when
/// drawn as a countdown next to a bar or wipe of `pixels` covering `total` seconds.
///
/// The steps move it by half a pixel at most, and fit the moments the text changes.
/// Half a second at most, so whatever a check leaves out is soon redrawn too
pub fn visible_time(remaining: f32, total: f32, pixels: f32) -> u32 {
    let half_pixel = if total > 0.0 { total / (pixels * 2.0) } else { f32::MAX };
    let limit = if remaining < 10.0 {
        half_pixel.min(0.05)
    } else {
        half_pixel
    };
    match [0.5, 0.25, 0.1, 0.05].into_iter().find(|&step| step <= limit) {
        Some(step) => (remaining / step) as u32,
        None => remaining.to_bits(),
    }
}

/// The range of every font scale setting
pub fn clamp_font_scale(font_scale: f32) -> f32 {
    font_scale.clamp(0.3, 3.0)
}

/// (ability id, size in pixels, grayscale) to scaled RGBA
type ScaledIcons = HashMap<(u64, u32, bool), Arc<Vec<u8>>>;

/// An icon scaled to `px`, in gray if asked. Scaled once and shared by every
/// overlay, so calling this on each draw is cheap
pub fn scaled_icon(ability_id: u64, icon: &IconData, px: u32, gray: bool) -> Arc<Vec<u8>> {
    static CACHE: OnceLock<Mutex<ScaledIcons>> = OnceLock::new();
    let (w, h, ref rgba) = **icon;
    let cache = || {
        CACHE
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    };
    let key = (ability_id, px, gray);
    if let Some(icon) = cache().get(&key) {
        return icon.clone();
    }
    // Scaled outside the lock so overlay threads don't wait on each other
    let mut scaled = scale_icon(rgba, w, h, px);
    if gray {
        desaturate_rgba(&mut scaled);
    }
    cache().entry(key).or_insert_with(|| Arc::new(scaled)).clone()
}

/// Desaturate an RGBA buffer in place (luma-weighted, slightly dimmed).
fn desaturate_rgba(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let luma = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) * 0.7;
        let v = luma as u8;
        px[0] = v;
        px[1] = v;
        px[2] = v;
    }
}

/// Scale icon to target size using nearest-neighbor sampling.
/// Transparent margins baked into the source art (game icons often carry a
/// 1-2px empty right/bottom edge) are trimmed so the icon fills the target.
fn scale_icon(src: &[u8], src_w: u32, src_h: u32, target_size: u32) -> Vec<u8> {
    let (off_x, off_y, crop_w, crop_h) = opaque_bounds(src, src_w, src_h);
    let mut dest = vec![0u8; (target_size * target_size * 4) as usize];
    let scale_x = crop_w as f32 / target_size as f32;
    let scale_y = crop_h as f32 / target_size as f32;
    for dy in 0..target_size {
        for dx in 0..target_size {
            let sx = off_x + ((dx as f32 * scale_x) as u32).min(crop_w - 1);
            let sy = off_y + ((dy as f32 * scale_y) as u32).min(crop_h - 1);
            let src_idx = ((sy * src_w + sx) * 4) as usize;
            let dest_idx = ((dy * target_size + dx) * 4) as usize;
            dest[dest_idx] = src[src_idx];
            dest[dest_idx + 1] = src[src_idx + 1];
            dest[dest_idx + 2] = src[src_idx + 2];
            dest[dest_idx + 3] = src[src_idx + 3];
        }
    }
    dest
}

/// Bounding box (x, y, w, h) of the non-transparent pixels in an RGBA buffer.
/// Returns the full image if it is entirely transparent.
fn opaque_bounds(src: &[u8], w: u32, h: u32) -> (u32, u32, u32, u32) {
    const ALPHA_MIN: u8 = 8;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if src[((y * w + x) * 4 + 3) as usize] >= ALPHA_MIN {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    if !found {
        return (0, 0, w, h);
    }
    (min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
}

/// tiny-skia stores premultiplied RGBA; PNG/browser input expects straight RGBA.
pub fn encode_png(width: u32, height: u32, mut rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = (((*channel as u32 * 255) + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }

    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(std::io::Cursor::new(&mut output), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer.write_image_data(&rgba).map_err(|error| error.to_string())?;
    }
    Ok(output)
}
