use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::widgets::{Align, TextLine, TextLook, colors};

#[derive(Debug, Clone)]
pub struct LabeledValue {
    pub label: String,
    pub value: String,
    pub label_color: Color,
    pub value_color: Color,
    pub label_bold: bool,
    pub value_bold: bool,
    /// Label font size relative to the value's
    pub label_scale: f32,
}

impl LabeledValue {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            label_color: colors::label_dim(),
            value_color: colors::white(),
            label_bold: true,
            value_bold: true,
            label_scale: 1.0,
        }
    }

    pub(crate) fn with_label_color(mut self, color: Color) -> Self {
        self.label_color = color;
        self
    }

    pub(crate) fn with_value_color(mut self, color: Color) -> Self {
        self.value_color = color;
        self
    }

    pub(crate) fn with_label_scale(mut self, scale: f32) -> Self {
        self.label_scale = scale;
        self
    }

    pub(crate) fn with_label_bold(mut self, bold: bool) -> Self {
        self.label_bold = bold;
        self
    }

    /// `y` is the baseline; the value keeps priority and the label truncates to the space left
    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, width: f32, font_size: f32) {
        let value_width = TextLine::new(&self.value, font_size, self.value_color, TextLook::Glow)
            .with_bold(self.value_bold)
            .with_align(Align::Right)
            .with_max_width(width)
            .draw(frame, x + width, y);

        let label_max = width - value_width - font_size * 0.4;
        if label_max > 0.0 {
            TextLine::new(
                &self.label,
                font_size * self.label_scale,
                self.label_color,
                TextLook::Glow,
            )
            .with_bold(self.label_bold)
            .with_max_width(label_max)
            .draw(frame, x, y);
        }
    }
}
