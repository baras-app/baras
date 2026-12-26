//! The icon column is always reserved so bars stay aligned; the bar overlaps the icon's right
//! edge by 1px so the pair reads as one shape under a single outline.

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::icons::IconData;
use crate::utils::scaled_icon;
use crate::widgets::{ProgressBar, colors, draw_icon_placeholder};

#[derive(Debug, Clone, Copy)]
pub(crate) struct IconBarRow {
    pub x: f32,
    pub width: f32,
    /// The icon is a square of this size
    pub height: f32,
    pub radius: f32,
    /// Frame scale factor; the bar overlaps the icon by 1px at this scale
    pub scale: f32,
    pub font_size: f32,
    /// The style's Bar Outline, around icon and bar together: (width in px, color)
    pub border: Option<(f32, Color)>,
}

impl IconBarRow {
    /// Rows as wide as the overlay's content
    pub fn new(frame: &OverlayFrame, height: f32, font_size: f32) -> Self {
        Self {
            x: frame.edge_margin(),
            width: frame.content_width(),
            height,
            radius: frame.bar_radius(),
            scale: frame.scale_factor(),
            font_size,
            border: frame.bar_outline(),
        }
    }

    pub(crate) fn height_around(icon_size: f32, scale: f32) -> f32 {
        icon_size.round() + 4.0 * scale
    }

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
        bar.render_unoutlined(
            frame,
            (bar_x, y, bar_width, size),
            self.font_size.min(size),
            self.radius,
        );
        if let Some((width, color)) = self.border {
            frame.stroke_rounded_rect(self.x, y, self.width, self.height, self.radius, width, color);
        }
    }

    /// Draw a count (stacks) in the bottom-right corner of the icon, after `render`
    pub fn draw_icon_badge(&self, frame: &mut OverlayFrame, y: f32, text: &str) {
        let font_size = self.height * 0.6;
        let inset = 2.0 * self.scale;
        let x = self.x + self.height - frame.measure_icon_text(text, font_size) - inset;
        frame.draw_icon_badge(text, x, y + self.height - inset, font_size, colors::white());
    }

    /// `stroke_width` is before scaling
    pub fn outline(&self, frame: &mut OverlayFrame, y: f32, stroke_width: f32, color: Color) {
        let stroke_width = stroke_width * self.scale;
        frame.stroke_rounded_rect(self.x, y, self.width, self.height, self.radius, stroke_width, color);
    }
}
