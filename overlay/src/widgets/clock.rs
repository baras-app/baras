//! One big centered time with an optional title above it

use crate::frame::OverlayFrame;
use crate::widgets::{Header, Underline};

const BASE_FONT_SIZE: f32 = 16.0;
const BASE_PADDING: f32 = 6.0;

pub struct Clock<'a> {
    pub title: Option<&'a str>,
    /// Title size relative to the time at font scale 1
    pub title_ratio: f32,
    /// Space above and below the title's line, before scaling
    pub title_spacing: f32,
    pub time: &'a str,
    /// Sizes the time only, not the title
    pub font_scale: f32,
}

impl Clock<'_> {
    fn title_font_size(&self, frame: &OverlayFrame) -> f32 {
        frame.scaled(BASE_FONT_SIZE) * self.title_ratio
    }

    fn time_font_size(&self, frame: &OverlayFrame) -> f32 {
        frame.font_size(BASE_FONT_SIZE, self.font_scale)
    }

    /// Total height with the padding above and below
    pub fn height(&self, frame: &OverlayFrame) -> f32 {
        let title = Header::space(
            self.title.is_some(),
            self.title_font_size(frame),
            frame.scaled(self.title_spacing),
            frame.scale_factor(),
        );
        frame.scaled(BASE_PADDING) * 2.0 + title + self.time_font_size(frame)
    }

    pub fn render(&self, frame: &mut OverlayFrame) {
        let padding = frame.scaled(BASE_PADDING);
        let width = frame.width() as f32;
        let color = frame.text_color();
        let mut y_cursor = padding;

        if let Some(title) = self.title {
            let (font_size, spacing) = (self.title_font_size(frame), frame.scaled(self.title_spacing));
            y_cursor = Header::new(title)
                .with_color(color)
                .with_centered(true)
                .with_underline(Underline::Title)
                .render(frame, padding, y_cursor, width - padding * 2.0, font_size, spacing);
        }

        // Bold with a heavy outline, to stay readable on a transparent background
        let font_size = self.time_font_size(frame);
        let (time_width, _) = frame.measure_text_styled(self.time, font_size, true, false);
        let time_x = (width - time_width) / 2.0;
        frame.draw_text_heavy(self.time, time_x, y_cursor + font_size, font_size, color, true);
    }
}
