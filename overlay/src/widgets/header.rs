//! Header widget for section titles with separator lines
//!
//! Renders a title with an optional separator line below.

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::widgets::text::BASELINE_DROP;
use crate::widgets::{Align, TextLine, TextLook, colors};

/// How far the line under a title reaches
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underline {
    /// The header's full width
    Full,
    /// Only as wide as the title text
    Title,
}

/// A thin horizontal line
pub fn draw_separator(frame: &mut OverlayFrame, x: f32, y: f32, width: f32, color: Color) {
    let thickness = 0.2 * frame.scale_factor();
    frame.fill_rect(x, y, width, thickness, color);
}

/// A section header with title and separator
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

    pub fn with_centered(mut self, centered: bool) -> Self {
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

    /// Render the header and return the y position after rendering.
    /// A title wider than `width` is cut with "…".
    ///
    /// # Arguments
    /// * `frame` - The overlay frame to render to
    /// * `x` - Left edge x position
    /// * `y` - Top y position
    /// * `width` - Total width available
    /// * `font_size` - Font size for title
    /// * `spacing` - Spacing after separator
    ///
    /// # Returns
    /// The y position after the header (ready for next content)
    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, font_size: f32, spacing: f32) -> f32 {
        let (centered, band) = (frame.style().title_centered, frame.style().title_band);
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
        let mut title_space = width;
        if let Some((text, right_font_size)) = &self.right_text {
            let right_width = TextLine::new(text, *right_font_size, self.color, TextLook::Glow)
                .with_align(Align::Right)
                .draw_middle(frame, x + width, title_y - font_size * BASELINE_DROP);
            title_space -= right_width + 4.0 * scale;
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
            .draw(frame, anchor, title_y);
        if !band {
            let (line_x, line_width) = match self.underline {
                Underline::Full => (x, width),
                Underline::Title if centered => (anchor - title_width / 2.0, title_width),
                Underline::Title => (x, title_width),
            };
            draw_separator(frame, line_x, sep_y, line_width, self.color);
        }

        y + Self::height(font_size, spacing, scale)
    }

    /// Total height a header uses (title + separator + trailing gap).
    /// Layout code reserves this up front; `render` returns `y + height`.
    pub fn height(font_size: f32, spacing: f32, scale: f32) -> f32 {
        font_size + spacing + 2.0 + spacing + 4.0 * scale
    }

    /// `height` when the header is shown, 0 otherwise
    pub fn space(show: bool, font_size: f32, spacing: f32, scale: f32) -> f32 {
        if show {
            Self::height(font_size, spacing, scale)
        } else {
            0.0
        }
    }
}

/// A footer with separator and one or two right-aligned values
///
/// Supports both single-column (just rate or just total) and two-column
/// (total + rate) layouts to match the progress bar display.
#[derive(Debug, Clone)]
pub struct Footer {
    /// Primary value displayed on the right (e.g., rate sum)
    pub value: String,
    /// Secondary value displayed in center (e.g., total sum)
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

    /// Set secondary value (displayed in center, e.g., total sum)
    pub fn with_secondary(mut self, value: impl Into<String>) -> Self {
        self.secondary_value = Some(value.into());
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Check if this is a two-column layout
    fn is_two_column(&self) -> bool {
        self.secondary_value.is_some()
    }

    /// Render the footer
    ///
    /// # Arguments
    /// * `frame` - The overlay frame to render to
    /// * `x` - Left edge x position
    /// * `y` - Top y position (where separator starts)
    /// * `width` - Total width available
    /// * `font_size` - Font size for value
    /// * `spacing` - Spacing between separator and value
    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, font_size: f32) {
        let text_padding = 4.0 * frame.scale_factor();
        let text_y = y + font_size;
        let is_two_col = self.is_two_column();

        // Use smaller font for two-column layout
        let effective_font_size = if is_two_col { font_size * 0.85 } else { font_size };

        // Draw primary value right-aligned
        let (text_width, _) = frame.measure_text(&self.value, effective_font_size);
        let primary_x = x + width - text_width - text_padding;
        frame.draw_text_glowed(&self.value, primary_x, text_y, effective_font_size, self.color);

        // Draw secondary value in center area (if present)
        if let Some(ref secondary) = self.secondary_value {
            // Position secondary value in the center-right area (similar to progress bar layout)
            let right_start = x + width * 0.71; // Match progress bar column layout
            let (secondary_width, _) = frame.measure_text(secondary, effective_font_size);
            let secondary_x = right_start - secondary_width - text_padding;
            frame.draw_text_glowed(secondary, secondary_x, text_y, effective_font_size, self.color);
        }
    }
}
