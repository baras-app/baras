//! Bar row with a reserved square icon column on the left
//!
//! Shared by every bar-style list (timers, cooldowns, DOT tracker, effects
//! A/B) and their move-mode previews. The icon column is always reserved so
//! bars stay aligned whether or not an entry has an icon; icon-less rows get
//! a tinted placeholder. The bar overlaps the icon's right edge by 1px so the
//! pair reads as one shape under a single outline.

use std::sync::Arc;

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::widgets::{ProgressBar, colors, draw_icon_placeholder};

/// Geometry for a column of icon + bar rows
#[derive(Debug, Clone, Copy)]
pub struct IconBarRow {
    /// Left edge of the icon column
    pub x: f32,
    /// Total width of icon + bar
    pub width: f32,
    /// Row height; the icon is a square of this size
    pub height: f32,
    pub radius: f32,
    /// Frame scale factor; the bar overlaps the icon by 1px at this scale
    scale: f32,
}

impl IconBarRow {
    pub fn new(x: f32, width: f32, height: f32, radius: f32, scale: f32) -> Self {
        Self {
            x,
            width,
            height,
            radius,
            scale,
        }
    }

    /// Size to request from `scaled_icon`
    pub fn icon_px(&self) -> u32 {
        self.height.round() as u32
    }

    /// Draw the icon scaled to `icon_px` (or a placeholder tinted from `bar_color`), then the bar.
    /// Returns true if a real icon was drawn.
    pub fn render(
        &self,
        frame: &mut OverlayFrame,
        y: f32,
        icon: Option<Arc<Vec<u8>>>,
        bar_color: Color,
        bar: &ProgressBar,
        font_size: f32,
    ) -> bool {
        let size = self.height;
        let drawn = match icon {
            Some(rgba) => {
                let px = self.icon_px();
                frame.draw_image(&rgba, px, px, self.x, y, size, size);
                true
            }
            None => {
                draw_icon_placeholder(frame, self.x, y, size, size, self.radius, bar_color);
                false
            }
        };

        let bar_x = self.x + size - self.scale;
        let bar_width = self.width - size + self.scale;
        bar.render(frame, bar_x, y, bar_width, size, font_size, self.radius);
        drawn
    }

    /// Draw a count (stacks/charges) in the bottom-right corner of the icon.
    /// Bold with a full glow so it reads over any icon art; call after
    /// `outline` so the border doesn't cut through the digits.
    pub fn draw_icon_badge(&self, frame: &mut OverlayFrame, y: f32, text: &str) {
        let font_size = self.height * 0.6;
        let inset = 2.0 * self.scale;
        let (text_w, _) = frame.measure_text_styled(text, font_size, true, false);
        let x = self.x + self.height - text_w - inset;
        let baseline = y + self.height - inset;
        frame.draw_text_with_glow(text, x, baseline, font_size, colors::white(), true, false);
    }

    /// Stroke one continuous outline around icon + bar
    pub fn outline(&self, frame: &mut OverlayFrame, y: f32, stroke_width: f32, color: Color) {
        frame.stroke_rounded_rect(self.x, y, self.width, self.height, self.radius, stroke_width, color);
    }
}
