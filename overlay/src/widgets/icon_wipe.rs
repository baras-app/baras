//! Countdown wipe over an ability or effect icon

use crate::frame::OverlayFrame;
use crate::widgets::colors;

/// Tint the icon for the time left, as the game does: fully covered at the
/// start, the tint clears from the top down until the icon is clear. The wipe
/// front gets a light line. `remaining` is the fraction of time left (1 = full)
pub fn draw_icon_wipe(frame: &mut OverlayFrame, x: f32, y: f32, size: f32, remaining: f32) {
    let tinted = size * remaining.clamp(0.0, 1.0);
    if tinted <= 1.0 {
        return;
    }
    let top = y + size - tinted;
    frame.fill_rect(x, top, size, tinted, colors::icon_wipe_tint());
    let edge = (size / 32.0).max(1.0);
    if tinted < size - edge {
        frame.fill_rect(x, top, size, edge, colors::icon_wipe_edge());
    }
}
