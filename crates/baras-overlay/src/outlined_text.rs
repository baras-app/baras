//! Text with a dark outline, drawn once and kept as a mask

use cosmic_text::{FontSystem, LayoutGlyph, SwashCache};
use tiny_skia::Color;

use crate::renderer::{blend, for_each_row, mul_255};

/// Offsets to the 8 pixels around one, for shadows and outlines
pub(crate) const SURROUNDING: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// Black copies of the text around it, at 1..=`rings` points
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outline {
    pub rings: u8,
    pub alpha: u8,
}

/// Opacity of the outline and of the text on top, for every pixel of the box around them
pub(crate) struct OutlinedText {
    /// Of the box, from the text's left end and baseline
    left: i32,
    top: i32,
    width: u32,
    pixels: Vec<[u8; 2]>,
}

impl OutlinedText {
    /// `x` shifts the glyphs by less than a pixel
    pub fn new(
        glyphs: &[LayoutGlyph],
        x: f32,
        scale: f32,
        outline: Outline,
        fonts: &mut FontSystem,
        cache: &mut SwashCache,
    ) -> Self {
        let images: Vec<_> = glyphs
            .iter()
            .filter_map(|glyph| {
                let glyph = glyph.physical((x, 0.0), scale);
                let image = cache.get_image(fonts, glyph.cache_key).clone()?;
                let place = image.placement;
                Some((glyph.x + place.left, glyph.y - place.top, place, image.data))
            })
            .collect();

        let distance = |ring: u8| (f32::from(ring) * scale).round() as i32;
        let rings = distance(outline.rings);
        let left = images.iter().map(|i| i.0).min().unwrap_or(0) - rings;
        let top = images.iter().map(|i| i.1).min().unwrap_or(0) - rings;
        let right = images.iter().map(|i| i.0 + i.2.width as i32).max().unwrap_or(0) + rings;
        let bottom = images.iter().map(|i| i.1 + i.2.height as i32).max().unwrap_or(0) + rings;
        let width = (right - left).max(0) as usize;
        let mut pixels = vec![[0; 2]; width * (bottom - top).max(0) as usize];

        let mut stamp = |layer: usize, dx: i32, dy: i32, opacity: u8| {
            for (x, y, place, data) in &images {
                let start = (x - left + dx) as usize + (y - top + dy) as usize * width;
                let rows = data
                    .chunks_exact(place.width.max(1) as usize)
                    .take(place.height as usize);
                for (row, coverage) in rows.enumerate() {
                    for (pixel, &a) in pixels[start + row * width..].iter_mut().zip(coverage) {
                        let a = mul_255(a, opacity);
                        pixel[layer] = a + mul_255(pixel[layer], 255 - a);
                    }
                }
            }
        };
        for ring in 1..=outline.rings {
            for (dx, dy) in SURROUNDING {
                stamp(0, dx * distance(ring), dy * distance(ring), outline.alpha);
            }
        }
        stamp(1, 0, 0, 255);

        Self {
            left,
            top,
            width: width as u32,
            pixels,
        }
    }

    /// Draw with the text's left end and baseline at `(x, y)`
    pub(crate) fn draw(&self, buffer: &mut [u8], window: (u32, u32), (x, y): (i32, i32), color: Color) {
        let color = color.to_color_u8();
        let rgb = [color.red(), color.green(), color.blue()];
        let width = self.width.max(1) as usize;
        let height = (self.pixels.len() / width) as u32;
        let area = (x + self.left, y + self.top, self.width, height);
        for_each_row(buffer, window, area, |pixels, row, first| {
            for (pixel, &[outline, text]) in pixels.iter_mut().zip(&self.pixels[row * width + first..]) {
                blend(pixel, [0; 3], mul_255(outline, color.alpha()));
                blend(pixel, rgb, mul_255(text, color.alpha()));
            }
        });
    }
}
