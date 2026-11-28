//! Where a map page's image draws something (`--map-pages`).
//!
//! Page rectangles overlap, and a page often leaves part of its rectangle
//! blank: a position counts for a page only where the image holds something.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;

use baras_types::MapDefinition;
use image_webp::WebPDecoder;

/// Alpha below this is blank (lossy alpha leaves faint noise)
const ALPHA_MIN: u8 = 16;
/// Meters around a position searched for drawn pixels: a raid against a wall
/// stands where the glow fades out
const REACH_M: f32 = 2.0;

struct Alpha {
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}

/// The pages' images, decoded the first time a position asks for one
pub struct PageImages {
    dir: PathBuf,
    /// `None` when the image could not be read: its whole rectangle counts
    pages: HashMap<String, Option<Alpha>>,
}

impl PageImages {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            pages: HashMap::new(),
        }
    }

    /// Whether `page`'s image draws something at or near a world position
    pub fn draws(&mut self, page: &MapDefinition, (x, y): (f32, f32)) -> bool {
        let dir = &self.dir;
        let Some(img) = self
            .pages
            .entry(page.image.clone())
            .or_insert_with(|| load(dir, &page.image))
        else {
            return true;
        };
        let b = &page.bounds;
        // The image's left and top edges are `min_x` and `min_y`, whichever way they run
        let (kx, ky) = (
            img.width as f32 / (b.max_x - b.min_x),
            img.height as f32 / (b.max_y - b.min_y),
        );
        let (px, py) = ((x - b.min_x) * kx, (y - b.min_y) * ky);
        let (rx, ry) = (
            (REACH_M * kx.abs()).ceil() as isize,
            (REACH_M * ky.abs()).ceil() as isize,
        );
        let (cx, cy) = (px as isize, py as isize);
        (cy - ry..=cy + ry)
            .filter(|&row| row >= 0 && (row as usize) < img.height)
            .any(|row| {
                (cx - rx..=cx + rx)
                    .filter(|&col| col >= 0 && (col as usize) < img.width)
                    .any(|col| img.alpha[row as usize * img.width + col as usize] >= ALPHA_MIN)
            })
    }
}

fn load(dir: &std::path::Path, image: &str) -> Option<Alpha> {
    let decoded = std::fs::read(dir.join(image))
        .map_err(|e| e.to_string())
        .and_then(|bytes| decode(bytes).map_err(|e| e.to_string()));
    match decoded {
        Ok(alpha) => alpha,
        Err(e) => {
            eprintln!("  ! {image}: {e}, its whole rectangle counts");
            None
        }
    }
}

/// The image's alpha channel; `None` for an opaque image
fn decode(bytes: Vec<u8>) -> Result<Option<Alpha>, image_webp::DecodingError> {
    let mut decoder = WebPDecoder::new(Cursor::new(bytes))?;
    if !decoder.has_alpha() {
        return Ok(None);
    }
    let (width, height) = decoder.dimensions();
    let mut rgba = vec![0; decoder.output_buffer_size().unwrap_or_default()];
    decoder.read_image(&mut rgba)?;
    Ok(Some(Alpha {
        width: width as usize,
        height: height as usize,
        alpha: rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect(),
    }))
}
