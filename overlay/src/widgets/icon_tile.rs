//! Ability icon with everything drawn on it

use std::sync::Arc;

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::utils::{IconRgba, scaled_icon};
use crate::widgets::{colors, draw_icon_wipe};

/// One square ability icon. The picture is scaled once and cached; the rest is
/// drawn over it each time
pub struct IconTile<'a> {
    /// Ability id and its picture; without one the tile is a `color` square
    pub icon: Option<(u64, &'a Arc<IconRgba>)>,
    pub color: Color,
    /// Share of the icon the wipe dims, from the top (0 = clear)
    pub dimmed: f32,
    pub border: Color,
    /// Count in the top-right corner and its font size
    pub count: Option<(&'a str, f32)>,
}

impl IconTile<'_> {
    pub const RADIUS: f32 = 3.0;

    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, size: f32) {
        let px = size.round() as u32;
        match self.icon.and_then(|(id, icon)| scaled_icon(id, px, Some(icon), false)) {
            Some(icon) => frame.draw_image(&icon, px, px, x, y, size, size),
            None => frame.fill_rounded_rect(x, y, size, size, Self::RADIUS, self.color),
        }

        draw_icon_wipe(frame, x, y, size, self.dimmed);
        frame.stroke_icon_outline(x, y, size, Self::RADIUS, 1.0);
        frame.stroke_rounded_rect(x, y, size, size, Self::RADIUS, 1.0, self.border);

        if let Some((text, font_size)) = self.count {
            let text_x = x + size - frame.measure_icon_text(text, font_size) - 2.0;
            frame.draw_icon_badge(text, text_x, y + font_size + 2.0, font_size, colors::icon_countdown());
        }
    }
}
