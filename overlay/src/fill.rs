//! Flat rectangles with smooth edges and rounded corners.
//!
//! Most of a frame is flat color. Only pixels near the border need their coverage
//! worked out; the rest of each row is filled in one go.

use tiny_skia::Color;

use crate::renderer::{CornerRadii, blend, for_each_row};

pub(crate) fn fill_shape(
    buffer: &mut [u8],
    window: (u32, u32),
    (x, y, w, h): (f32, f32, f32, f32),
    radii: CornerRadii,
    color: Color,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let [top_left, top_right, bottom_right, bottom_left] = radii.map(|r| r.min(w / 2.0).min(h / 2.0));
    let (right, bottom) = (x + w, y + h);
    let color = color.to_color_u8();
    let rgb = [color.red(), color.green(), color.blue()];
    let shade = |coverage: f32| (f32::from(color.alpha()) * coverage).round() as u8;

    let origin = (x.floor(), y.floor());
    let size = (right.ceil() - origin.0, bottom.ceil() - origin.1);
    let area = (origin.0 as i32, origin.1 as i32, size.0 as u32, size.1 as u32);
    for_each_row(buffer, window, area, |pixels, row, first| {
        let py = origin.1 + row as f32;
        let covered_y = overlap(py, y, bottom);
        let cy = py + 0.5;
        let (left_radius, right_radius) = if cy < y + h / 2.0 {
            (top_left, top_right)
        } else {
            (bottom_left, bottom_right)
        };
        // How far this row is into a corner's square, measured to the corner's center
        let into = |radius: f32| (y + radius - cy).max(cy - (bottom - radius));
        let coverage = |px: f32| {
            let cx = px + 0.5;
            let (radius, dx) = if cx < x + w / 2.0 {
                (left_radius, x + left_radius - cx)
            } else {
                (right_radius, cx - (right - right_radius))
            };
            let dy = into(radius);
            if radius > 0.0 && dx > 0.0 && dy > 0.0 {
                (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
            } else {
                overlap(px, x, right) * covered_y
            }
        };

        // Columns where neither the corners nor the sides matter
        let margin = |radius: f32| if into(radius) > 0.0 { radius } else { 0.0 };
        let column = |px: f32| (px - origin.0 - first as f32).clamp(0.0, pixels.len() as f32) as usize;
        let inner_start = column((x + margin(left_radius)).ceil());
        let inner_end = column((right - margin(right_radius)).floor()).max(inner_start);

        let (start, rest) = pixels.split_at_mut(inner_start);
        let (inner, end) = rest.split_at_mut(inner_end - inner_start);
        for (edge, offset) in [(start, 0), (end, inner_end)] {
            for (col, pixel) in edge.iter_mut().enumerate() {
                let px = origin.0 + (first + offset + col) as f32;
                blend(pixel, rgb, shade(coverage(px)));
            }
        }
        match shade(covered_y) {
            255 => inner.fill([rgb[0], rgb[1], rgb[2], 255]),
            alpha => inner.iter_mut().for_each(|pixel| blend(pixel, rgb, alpha)),
        }
    });
}

/// How much of the pixel starting at `pixel` lies between `start` and `end`
fn overlap(pixel: f32, start: f32, end: f32) -> f32 {
    (end.min(pixel + 1.0) - start.max(pixel)).clamp(0.0, 1.0)
}
