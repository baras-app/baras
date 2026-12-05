//! Countdown wipe over an ability or effect icon

use crate::frame::OverlayFrame;
use crate::widgets::colors;

/// Dim the top `dimmed` fraction of the icon (0 = clear, 1 = fully dimmed),
/// with a light line at the wipe front. Effects pass time elapsed, so the veil
/// grows down a bright icon; cooldowns pass time left, so it retreats upward
/// and a clear icon means ready
pub fn draw_icon_wipe(frame: &mut OverlayFrame, x: f32, y: f32, size: f32, dimmed: f32) {
    let Some(veil) = draw_icon_veil(frame, x, y, size, dimmed) else {
        return;
    };
    // Unsnapped, so it moves at the overlay's frame rate. Not below 1.5px: a
    // thinner line is anti-aliased across two rows with neither fully lit, so
    // it pulses between sharp and faint as it moves
    let edge = (size / 32.0).max(1.5);
    if veil < size - edge {
        frame.fill_rect(x, y + veil - edge, size, edge, colors::icon_wipe_edge());
    }
}

/// The dimming veil of [`draw_icon_wipe`] without the front line, for colored
/// squares whose own fill already marks the front. Returns the veil height drawn
pub fn draw_icon_veil(frame: &mut OverlayFrame, x: f32, y: f32, size: f32, dimmed: f32) -> Option<f32> {
    let veil = size * dimmed.clamp(0.0, 1.0);
    if veil <= 1.0 || !crate::animation::is_icon_wipe_enabled() {
        return None;
    }
    frame.fill_rect(x, y, size, veil, colors::icon_wipe_tint());
    Some(veil)
}
