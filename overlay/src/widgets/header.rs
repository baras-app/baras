use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::widgets::{Align, TextLine, TextLook, colors};
use crate::widgets::{ProgressBar, text::BASELINE_DROP};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underline {
    Full,
    Title,
}

/// Unscaled thickness of the line under a title
const SEPARATOR_THICKNESS: f32 = 0.2;

pub fn draw_separator(frame: &mut OverlayFrame, x: f32, y: f32, width: f32, color: Color) {
    let thickness = frame.scaled(SEPARATOR_THICKNESS);
    frame.fill_rect(x, y, width, thickness, color);
}

pub use baras_types::DIVIDER_THICKNESS;

pub fn draw_divider(frame: &mut OverlayFrame, x: f32, y: f32, width: f32) {
    frame.fill_rect(x, y, width, DIVIDER_THICKNESS, colors::separator_line());
}

#[derive(Debug, Clone)]
pub struct Header {
    pub title: String,
    pub color: Color,
    pub centered: bool,
    pub underline: Underline,
    /// Text at the right end and its font size; the title makes room for it
    pub right_text: Option<(String, f32)>,
}

impl Header {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            color: colors::white(),
            centered: false,
            underline: Underline::Full,
            right_text: None,
        }
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub(crate) fn with_centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    pub fn with_underline(mut self, underline: Underline) -> Self {
        self.underline = underline;
        self
    }

    pub fn with_right_text(mut self, text: impl Into<String>, font_size: f32) -> Self {
        self.right_text = Some((text.into(), font_size));
        self
    }

    /// Returns the y after the header; a title wider than `width` is cut with "…"
    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, font_size: f32, spacing: f32) -> f32 {
        let band = frame.style().title_band;
        let scale = frame.scale_factor();
        let title_y = y + font_size;
        let sep_y = title_y + spacing + 2.0;
        if band {
            frame.fill_rect(
                x,
                y - 2.0 * scale,
                width,
                sep_y - y + 2.0 * scale,
                colors::header_band(),
            );
        }
        let line = self.draw_texts(frame, x, width, title_y - font_size * BASELINE_DROP, font_size);
        if !band {
            draw_separator(frame, line.0, sep_y, line.1, self.color);
        }

        y + Self::height(font_size, spacing, scale)
    }

    /// Render the header as one row of a list: `height` tall, its text centered
    /// like a bar's, the band filling the row or the line at its bottom
    pub fn render_row(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, height: f32, font_size: f32) {
        let band = frame.style().title_band;
        if band {
            let radius = frame.bar_radius();
            frame.fill_rounded_rect(x, y, width, height, radius, colors::header_band());
        }
        let line = self.draw_texts(frame, x, width, y + height / 2.0, font_size);
        if !band {
            let thickness = frame.scaled(SEPARATOR_THICKNESS);
            frame.fill_rect(line.0, y + height - thickness, line.1, thickness, self.color);
        }
    }

    fn draw_texts(&self, frame: &mut OverlayFrame, x: f32, width: f32, middle: f32, font_size: f32) -> (f32, f32) {
        let (centered, band) = (frame.style().title_centered, frame.style().title_band);
        let mut title_space = width;
        if let Some((text, right_font_size)) = &self.right_text {
            let right_width = TextLine::new(text, *right_font_size, self.color, TextLook::Glow)
                .with_align(Align::Right)
                .draw_middle(frame, x + width, middle);
            title_space -= right_width + frame.scaled(4.0);
        }
        let centered = self.centered || centered;
        let (align, anchor) = if centered {
            (Align::Center, x + title_space / 2.0)
        } else {
            (Align::Left, x)
        };
        // Banded titles (StarParse look) are bold
        let title_width = TextLine::new(&self.title, font_size, self.color, TextLook::Glow)
            .with_bold(band)
            .with_align(align)
            .with_max_width(title_space)
            .draw_middle(frame, anchor, middle);
        match self.underline {
            Underline::Full => (x, width),
            Underline::Title if centered => (anchor - title_width / 2.0, title_width),
            Underline::Title => (x, title_width),
        }
    }

    /// Title + separator + trailing gap; `render` returns `y + height`
    pub fn height(font_size: f32, spacing: f32, scale: f32) -> f32 {
        baras_types::header_height(font_size, spacing, scale)
    }

    pub(crate) fn space(show: bool, font_size: f32, spacing: f32, scale: f32) -> f32 {
        if show {
            Self::height(font_size, spacing, scale)
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone)]
pub struct Footer {
    pub value: String,
    pub secondary_value: Option<String>,
    pub color: Color,
}

impl Footer {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            secondary_value: None,
            color: colors::white(),
        }
    }

    pub(crate) fn with_secondary(mut self, value: impl Into<String>) -> Self {
        self.secondary_value = Some(value.into());
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, font_size: f32) {
        // The text's baseline sits one font size below the top
        let height = font_size * 2.0 * (1.0 - BASELINE_DROP);
        self.render_row(frame, (x, y, width, height), font_size);
    }

    pub fn render_row(&self, frame: &mut OverlayFrame, row: (f32, f32, f32, f32), font_size: f32) {
        let mut columns = ProgressBar::new("", 0.0)
            .with_text_color(self.color)
            .with_right_text(&self.value);
        columns.center_text = self.secondary_value.clone();
        columns.draw_texts(frame, row, font_size);
    }
}
