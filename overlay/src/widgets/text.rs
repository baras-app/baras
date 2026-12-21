//! One line of text: cut to fit, aligned and placed

use tiny_skia::Color;

use crate::frame::OverlayFrame;

/// Where a line of text sits below its middle, as a share of its size
pub(super) const BASELINE_DROP: f32 = 0.35;

/// Between the lines beside an icon
const LINE_GAP: f32 = 2.0;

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

    pub(crate) fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn with_align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Cut the text with "…" beyond this width
    pub(crate) fn with_max_width(mut self, max_width: f32) -> Self {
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

/// Draw one or two lines at `x`, vertically centered together on an icon's
/// `middle` and cut at the content's right edge. Returns the last line's right
/// end and baseline
pub fn draw_beside_icon(frame: &mut OverlayFrame, x: f32, middle: f32, lines: &[TextLine]) -> (f32, f32) {
    let max_width = frame.width() as f32 - frame.edge_margin() - x;
    let height: f32 = lines.iter().map(|line| line.font_size).sum();
    let gaps = lines.len().saturating_sub(1) as f32 * LINE_GAP;
    let mut top = middle - (height + gaps) / 2.0;
    let mut end = (x, middle);
    for line in lines {
        let baseline = top + line.font_size * (0.5 + BASELINE_DROP);
        end = (x + line.with_max_width(max_width).draw(frame, x, baseline), baseline);
        top += line.font_size + LINE_GAP;
    }
    end
}

/// Break `text` on spaces into lines that fit `max_width`; a longer word overflows
pub fn wrap_words(frame: &mut OverlayFrame, text: &str, font_size: f32, max_width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(line) = lines.last_mut() {
            let candidate = format!("{line} {word}");
            if frame.measure_text(&candidate, font_size).0 <= max_width {
                *line = candidate;
                continue;
            }
        }
        lines.push(word.to_string());
    }
    lines
}
