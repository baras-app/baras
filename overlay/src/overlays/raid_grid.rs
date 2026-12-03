//! Window sizing for a raid grid change

use super::raid::{RaidGridLayout, raid_slot_geometry};
use crate::platform::MonitorInfo;

/// Window size for `new` that keeps each frame the size it has at `(width, height)` with `old`
pub fn grown_size(width: u32, height: u32, old: RaidGridLayout, new: RaidGridLayout, frame_spacing: f32) -> (u32, u32) {
    let frame = raid_slot_geometry(width, height, old, frame_spacing);
    let columns = new.columns.max(1) as f32;
    let rows = new.rows.max(1) as f32;
    let mut padding = frame.padding;
    let (mut w, mut h) = (width as f32, height as f32);

    // Padding scales with the window size, so settle it over a few passes
    for _ in 0..3 {
        w = 2.0 * padding + columns * frame.frame_width + (columns - 1.0) * frame.gap;
        h = 2.0 * padding + rows * frame.frame_height + (rows - 1.0) * frame.gap;
        padding = raid_slot_geometry(w.round() as u32, h.round() as u32, new, frame_spacing).padding;
    }

    (w.round().max(1.0) as u32, h.round().max(1.0) as u32)
}

/// Cap `(width, height)` to the monitor, then shift `(x, y)` so the window lies inside it.
/// A window flush against the right or bottom edge stays flush, so a grid placed
/// against that edge stays there as it grows and shrinks. A grid the edge pushed
/// inward while growing counts as flush once it touches it.
pub(crate) fn fit_to_monitor(
    (x, y): (i32, i32),
    (old_width, old_height): (u32, u32),
    (width, height): (u32, u32),
    monitor: &MonitorInfo,
) -> (i32, i32, u32, u32) {
    let width = width.min(monitor.width);
    let height = height.min(monitor.height);
    let right = monitor.x + monitor.width as i32;
    let bottom = monitor.y + monitor.height as i32;
    let x = if x + old_width as i32 >= right {
        right - width as i32
    } else {
        x
    };
    let y = if y + old_height as i32 >= bottom {
        bottom - height as i32
    } else {
        y
    };
    let x = x.min(right - width as i32).max(monitor.x);
    let y = y.min(bottom - height as i32).max(monitor.y);
    (x, y, width, height)
}
