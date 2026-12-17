//! One line of text: cut to fit, aligned and placed

use tiny_skia::Color;

use crate::frame::OverlayFrame;

/// Where a line of text sits below its middle, as a share of its size
pub(super) const BASELINE_DROP: f32 = 0.35;

/// What keeps text readable over what is behind it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextLook {
    /// Soft dark glow: on bars and the overlay's background
    Glow,
    /// Near-opaque outline: over or beside icons, or floating over the game
    Heavy,
    /// `Heavy`, kept to one ring at any size: small dense squares
    HeavyThin,
    /// Nothing: on solid fills
    Plain,
}

/// Which point of the text `x` is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct TextLine<'a> {
    text: &'a str,
    font_size: f32,
    color: Color,
    look: TextLook,
    bold: bool,
    align: Align,
    max_width: Option<f32>,
}

impl<'a> TextLine<'a> {
    pub fn new(text: &'a str, font_size: f32, color: Color, look: TextLook) -> Self {
        Self {
            text,
            font_size,
            color,
            look,
            bold: false,
            align: Align::Left,
            max_width: None,
        }
    }

    /// Bold text on a bar
    pub fn on_bar(text: &'a str, font_size: f32, color: Color) -> Self {
        Self::new(text, font_size, color, TextLook::Glow).with_bold(true)
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn with_align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Cut the text with "…" beyond this width
    pub fn with_max_width(mut self, max_width: f32) -> Self {
        self.max_width = Some(max_width.max(0.0));
        self
    }

    /// Draw with the text's baseline at `y`, returning the width drawn
    pub fn draw(&self, frame: &mut OverlayFrame, x: f32, y: f32) -> f32 {
        let &Self {
            font_size, color, bold, ..
        } = self;
        let cut = self
            .max_width
            .map(|max_width| frame.truncate_to_width(self.text, max_width, font_size, bold));
        let text = cut.as_deref().unwrap_or(self.text);
        let (width, _) = frame.measure_text_styled(text, font_size, bold, false);
        let x = match self.align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        match self.look {
            TextLook::Glow => frame.draw_text_with_glow(text, x, y, font_size, color, bold, false),
            TextLook::Heavy => frame.draw_text_heavy(text, x, y, font_size, color, bold),
            TextLook::HeavyThin => frame.draw_text_heavy_thin(text, x, y, font_size, color, bold),
            TextLook::Plain => frame.draw_text_styled(text, x, y, font_size, color, bold, false),
        }
        width
    }

    /// Draw with the text vertically centered on `middle`, returning the width drawn
    pub fn draw_middle(&self, frame: &mut OverlayFrame, x: f32, middle: f32) -> f32 {
        self.draw(frame, x, middle + self.font_size * BASELINE_DROP)
    }
}
