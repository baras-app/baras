//! Filled rectangles with smooth edges and rounded corners.
//!
//! They are most of a frame. Only pixels near the border need their coverage
//! worked out; the rest of each row is filled in one go.

use tiny_skia::Color;

use crate::renderer::{CornerRadii, blend, for_each_row};

/// Alpha in the last byte, not premultiplied
type Rgba = [u8; 4];

pub(crate) enum Fill {
    Flat(Color),
    /// Fades from one point and color to another, straight across or straight down
    Gradient {
        from: (f32, f32),
        to: (f32, f32),
        start: Color,
        end: Color,
    },
}

impl Fill {
    /// Color of the pixel at `(x, y)`
    fn at(&self, x: f32, y: f32) -> Rgba {
        let (start, end, t) = match *self {
            Fill::Flat(color) => (color, color, 0.0),
            Fill::Gradient { from, to, start, end } if self.is_across() => {
                (start, end, (x + 0.5 - from.0) / (to.0 - from.0))
            }
            Fill::Gradient { from, to, start, end } => {
                (start, end, (y + 0.5 - from.1) / (to.1 - from.1).max(f32::EPSILON))
            }
        };
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| ((a + (b - a) * t) * 255.0 + 0.5) as u8;
        [
            mix(start.red(), end.red()),
            mix(start.green(), end.green()),
            mix(start.blue(), end.blue()),
            mix(start.alpha(), end.alpha()),
        ]
    }

    /// Whether the color differs between columns
    fn is_across(&self) -> bool {
        matches!(self, Fill::Gradient { from, to, .. } if from.0 != to.0)
    }
}

/// A rectangle with rounded corners
struct Shape {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radii: CornerRadii,
}

impl Shape {
    /// `grow` moves every side outward; negative = inward
    fn new((x, y, w, h): (f32, f32, f32, f32), radii: CornerRadii, grow: f32) -> Self {
        let (w, h) = (w + grow * 2.0, h + grow * 2.0);
        let limit = (w.min(h) / 2.0).max(0.0);
        Self {
            left: x - grow,
            top: y - grow,
            right: x - grow + w,
            bottom: y - grow + h,
            radii: radii.map(|r| if r > 0.0 { (r + grow).clamp(0.0, limit) } else { 0.0 }),
        }
    }

    /// How much of the pixel at `(x, y)` is inside
    fn coverage(&self, x: f32, y: f32) -> f32 {
        let (cx, cy) = (x + 0.5, y + 0.5);
        let on_left = cx * 2.0 < self.left + self.right;
        let on_top = cy * 2.0 < self.top + self.bottom;
        let [top_left, top_right, bottom_right, bottom_left] = self.radii;
        let radius = match (on_top, on_left) {
            (true, true) => top_left,
            (true, false) => top_right,
            (false, false) => bottom_right,
            (false, true) => bottom_left,
        };
        // Distance into the corner's square, from the corner's center
        let dx = (self.left + radius - cx).max(cx - (self.right - radius));
        let dy = (self.top + radius - cy).max(cy - (self.bottom - radius));
        if radius > 0.0 && dx > 0.0 && dy > 0.0 {
            (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0)
        } else {
            overlap(x, self.left, self.right) * overlap(y, self.top, self.bottom)
        }
    }
}

pub(crate) fn fill_shape(
    buffer: &mut [u8],
    window: (u32, u32),
    rect: (f32, f32, f32, f32),
    radii: CornerRadii,
    fill: &Fill,
) {
    if rect.2 > 0.0 && rect.3 > 0.0 {
        draw(buffer, window, &Shape::new(rect, radii, 0.0), None, fill);
    }
}

/// Draw a border of `width` centered on the rectangle's edge
pub(crate) fn stroke_shape(
    buffer: &mut [u8],
    window: (u32, u32),
    rect: (f32, f32, f32, f32),
    radii: CornerRadii,
    width: f32,
    color: Color,
) {
    if rect.2 > 0.0 && rect.3 > 0.0 {
        let outer = Shape::new(rect, radii, width / 2.0);
        let hole = Shape::new(rect, radii, -width / 2.0);
        draw(buffer, window, &outer, Some(&hole), &Fill::Flat(color));
    }
}

/// Fill a shape, except for a hole in it
fn draw(buffer: &mut [u8], window: (u32, u32), shape: &Shape, hole: Option<&Shape>, fill: &Fill) {
    let origin = (shape.left.floor(), shape.top.floor());
    let size = (shape.right.ceil() - origin.0, shape.bottom.ceil() - origin.1);
    let area = (origin.0 as i32, origin.1 as i32, size.0 as u32, size.1 as u32);
    let coverage = |x: f32, y: f32| shape.coverage(x, y) - hole.map_or(0.0, |hole| hole.coverage(x, y));

    // Past the corners and the border, every pixel of a row is covered the same
    let border = hole.map_or(0.0, |hole| hole.left - shape.left);
    let corner = shape.radii.into_iter().fold(border, f32::max);
    let middle = shape.left + (shape.right - shape.left) / 2.0;

    // Every row of a fade across is the same; otherwise a row is one color
    let columns: Option<Vec<Rgba>> = fill
        .is_across()
        .then(|| (0..area.2).map(|col| fill.at(origin.0 + col as f32, 0.0)).collect());

    for_each_row(buffer, window, area, |pixels, row, first| {
        let y = origin.1 + row as f32;
        let row_color = fill.at(0.0, y);
        let in_corners = y < shape.top + corner || y + 1.0 > shape.bottom - corner;
        let edge = if in_corners { corner } else { border }.ceil() + 1.0;
        let column = |col: f32| (col - first as f32).clamp(0.0, pixels.len() as f32) as usize;
        let inner_start = column(edge);
        let inner_end = column(size.0 - edge).max(inner_start);

        for col in (0..inner_start).chain(inner_end..pixels.len()) {
            let [r, g, b, a] = columns.as_ref().map_or(row_color, |c| c[first + col]);
            let covered = coverage(origin.0 + (first + col) as f32, y);
            blend(&mut pixels[col], [r, g, b], shade(a, covered));
        }

        let inner = &mut pixels[inner_start..inner_end];
        if inner.is_empty() {
            return;
        }
        let covered = coverage(middle, y);
        if let Some(columns) = &columns {
            let colors = &columns[first + inner_start..][..inner.len()];
            if covered == 1.0 && colors.iter().all(|c| c[3] == 255) {
                inner.copy_from_slice(colors);
            } else {
                for (pixel, &[r, g, b, a]) in inner.iter_mut().zip(colors) {
                    blend(pixel, [r, g, b], shade(a, covered));
                }
            }
            return;
        }
        let [r, g, b, a] = row_color;
        match shade(a, covered) {
            0 => {}
            255 => inner.fill([r, g, b, 255]),
            alpha => blend_row(inner, [r, g, b], alpha),
        }
    });
}

/// `blend` with one color, in a form the compiler turns into SIMD: 16 bytes at a time
fn blend_row(pixels: &mut [[u8; 4]], [r, g, b]: [u8; 3], alpha: u8) {
    let rest = u16::from(255 - alpha);
    let add: [u16; 16] = std::array::from_fn(|i| u16::from([r, g, b, 255][i % 4]) * u16::from(alpha));
    let (blocks, tail) = pixels.as_flattened_mut().as_chunks_mut::<16>();
    for block in blocks {
        for (out, add) in block.iter_mut().zip(add) {
            *out = ((u16::from(*out) * rest + add) / 255) as u8;
        }
    }
    for pixel in tail.as_chunks_mut().0 {
        blend(pixel, [r, g, b], alpha);
    }
}

fn shade(alpha: u8, coverage: f32) -> u8 {
    (f32::from(alpha) * coverage + 0.5) as u8
}

/// How much of the pixel starting at `pixel` lies between `start` and `end`
fn overlap(pixel: f32, start: f32, end: f32) -> f32 {
    (end.min(pixel + 1.0) - start.max(pixel)).clamp(0.0, 1.0)
}
