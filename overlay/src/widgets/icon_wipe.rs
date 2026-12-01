//! Countdown wipe over an ability or effect icon

use crate::frame::OverlayFrame;
use crate::widgets::colors;

/// Dim the top `dimmed` fraction of the icon (0 = clear, 1 = fully dimmed),
/// with a light line at the wipe front. Effects pass time elapsed, so the veil
/// grows down a bright icon; cooldowns pass time left, so it retreats upward
/// and a clear icon means ready
pub fn draw_icon_wipe(frame: &mut OverlayFrame, x: f32, y: f32, size: f32, dimmed: f32) {
    let veil = size * dimmed.clamp(0.0, 1.0);
    if veil <= 1.0 || !crate::animation::is_icon_wipe_enabled() {
        return;
    }
    frame.fill_rect(x, y, size, veil, colors::icon_wipe_tint());
    let edge = (size / 32.0).max(1.0);
    if veil < size - edge {
        frame.fill_rect(x, y + veil - edge, size, edge, colors::icon_wipe_edge());
    }
}
