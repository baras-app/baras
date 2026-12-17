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
    /// Draw the picture in gray
    pub gray: bool,
    pub color: Color,
    /// Share of the icon the wipe dims, from the top (0 = clear)
    pub dimmed: f32,
    /// None: white around a picture, the square's own color otherwise, so it
    /// stays recognizable under the wipe
    pub border: Option<Color>,
    /// Centered text (countdown, big stack count)
    pub center: Option<IconText<'a>>,
    pub badges: &'a [(IconCorner, IconText<'a>)],
}

#[derive(Debug, Clone, Copy)]
pub struct IconText<'a> {
    pub text: &'a str,
    pub font_size: f32,
    pub color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconCorner {
    TopLeft,
    TopRight,
    BottomRight,
}

impl IconTile<'_> {
    pub const RADIUS: f32 = 3.0;

    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, size: f32) {
        let px = size.round() as u32;
        let picture = self
            .icon
            .and_then(|(id, icon)| scaled_icon(id, px, Some(icon), self.gray));
        match &picture {
            Some(picture) => frame.draw_image(picture, px, px, x, y, size, size),
            None => frame.fill_rounded_rect(x, y, size, size, Self::RADIUS, self.color),
        }

        draw_icon_wipe(frame, x, y, size, self.dimmed);
        let border = self.border.unwrap_or_else(|| match picture {
            Some(_) => colors::white(),
            None => {
                let mut opaque = self.color;
                opaque.set_alpha(1.0);
                opaque
            }
        });
        frame.stroke_icon_outline(x, y, size, Self::RADIUS, 1.0);
        frame.stroke_rounded_rect(x, y, size, size, Self::RADIUS, 1.0, border);

        if let Some(IconText { text, font_size, color }) = self.center {
            let text_x = x + (size - frame.measure_icon_text(text, font_size)) / 2.0;
            let text_y = y + size / 2.0 + font_size * 0.4;
            frame.draw_icon_text(text, text_x, text_y, font_size, color);
        }
        for (corner, IconText { text, font_size, color }) in self.badges {
            let text_x = match corner {
                IconCorner::TopLeft => x + 2.0,
                _ => x + size - frame.measure_icon_text(text, *font_size) - 2.0,
            };
            let text_y = match corner {
                IconCorner::BottomRight => y + size - 3.0,
                _ => y + font_size + 2.0,
            };
            frame.draw_icon_badge(text, text_x, text_y, *font_size, *color);
        }
    }
}
