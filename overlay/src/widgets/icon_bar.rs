//! Bar row with a reserved square icon column on the left
//!
//! Shared by every bar-style list (timers, cooldowns, DOT tracker, effects
//! A/B) and their move-mode previews. The icon column is always reserved so
//! bars stay aligned whether or not an entry has an icon; icon-less rows get
//! a tinted placeholder. The bar overlaps the icon's right edge by 1px so the
//! pair reads as one shape under a single outline.

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::icons::IconData;
use crate::utils::scaled_icon;
use crate::widgets::{ProgressBar, colors, draw_icon_placeholder};

/// Width of the border setting's outline, before scaling
const BORDER_WIDTH: f32 = 0.8;

/// What the rows of one list share
#[derive(Debug, Clone, Copy)]
pub(crate) struct IconBarRow {
    /// Left edge of the icon column
    pub x: f32,
    /// Total width of icon + bar
    pub width: f32,
    /// Row height; the icon is a square of this size
    pub height: f32,
    pub radius: f32,
    /// Frame scale factor; the bar overlaps the icon by 1px at this scale
    pub scale: f32,
    pub font_size: f32,
    /// Outline around icon + bar
    pub border: Option<Color>,
}

impl IconBarRow {
    /// Rows as wide as the overlay's content
    pub fn new(frame: &OverlayFrame, height: f32, font_size: f32, border: Option<Color>) -> Self {
        Self {
            x: frame.edge_margin(),
            width: frame.content_width(),
            height,
            radius: frame.bar_radius(),
            scale: frame.scale_factor(),
            font_size,
            border,
        }
    }

    /// Height of a row that wraps an icon of `icon_size`
    pub(crate) fn height_around(icon_size: f32, scale: f32) -> f32 {
        icon_size.round() + 4.0 * scale
    }

    /// Draw the icon (or a placeholder in the bar's color), the bar and the border
    pub fn render(
        &self,
        frame: &mut OverlayFrame,
        y: f32,
        icon: Option<(u64, &IconData)>,
        gray: bool,
        bar: &ProgressBar,
    ) {
        let size = self.height;
        if let Some((id, icon)) = icon {
            let px = size.round() as u32;
            let picture = scaled_icon(id, icon, px, gray);
            frame.draw_image(&picture, px, px, self.x, y, size, size);
        } else {
            draw_icon_placeholder(frame, self.x, y, size, size, self.radius, bar.fill_color);
        }

        let bar_x = self.x + size - self.scale;
        let bar_width = self.width - size + self.scale;
        bar.render(frame, bar_x, y, bar_width, size, self.font_size, self.radius);
        if let Some(color) = self.border {
            self.outline(frame, y, BORDER_WIDTH, color);
        }
    }

    /// Draw a count (stacks) in the bottom-right corner of the icon, after `render`
    pub fn draw_icon_badge(&self, frame: &mut OverlayFrame, y: f32, text: &str) {
        let font_size = self.height * 0.6;
        let inset = 2.0 * self.scale;
        let x = self.x + self.height - frame.measure_icon_text(text, font_size) - inset;
        frame.draw_icon_badge(text, x, y + self.height - inset, font_size, colors::white());
    }

    /// Stroke one continuous outline around icon + bar; `stroke_width` is before scaling
    pub fn outline(&self, frame: &mut OverlayFrame, y: f32, stroke_width: f32, color: Color) {
        let stroke_width = stroke_width * self.scale;
        frame.stroke_rounded_rect(self.x, y, self.width, self.height, self.radius, stroke_width, color);
    }
}
