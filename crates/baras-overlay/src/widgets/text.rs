use tiny_skia::Color;

use crate::frame::OverlayFrame;

/// Where a line of text sits below its middle, as a share of its size
pub(super) const BASELINE_DROP: f32 = 0.35;

/// Between the lines beside an icon
const LINE_GAP: f32 = 2.0;

/// In px: text is not shrunk below this to make room for a second line
pub(super) const MIN_STACKED_SIZE: f32 = 9.0;

/// Between texts on one line, relative to the font size
pub(crate) const INLINE_GAP: f32 = 0.6;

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

    pub fn on_bar(text: &'a str, font_size: f32, color: Color) -> Self {
        Self::new(text, font_size, color, TextLook::Glow).with_bold(true)
    }

    pub(crate) fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    pub fn with_align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub(crate) fn with_max_width(mut self, max_width: f32) -> Self {
        self.max_width = Some(max_width.max(0.0));
        self
    }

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

    pub fn draw_middle(&self, frame: &mut OverlayFrame, x: f32, middle: f32) -> f32 {
        self.draw(frame, x, middle + self.font_size * BASELINE_DROP)
    }
}

/// One or two lines centered together on an icon's `middle`, cut at the content's right edge and shrunk to the row.
/// In a row too low for readable lines they go side by side. Returns the last line's right end, baseline and font size
pub fn draw_beside_icon(
    frame: &mut OverlayFrame,
    x: f32,
    middle: f32,
    row_height: f32,
    lines: &[TextLine],
) -> (f32, f32, f32) {
    let max_width = frame.width() as f32 - frame.edge_margin() - x;
    let height: f32 = lines.iter().map(|line| line.font_size).sum();
    let gaps = lines.len().saturating_sub(1) as f32 * LINE_GAP;
    let shrink = ((row_height - gaps) / height).min(1.0);
    let smallest = lines.iter().map(|line| line.font_size).fold(f32::MAX, f32::min);
    if lines.len() > 1 && shrink < 1.0 && smallest * shrink < MIN_STACKED_SIZE {
        return draw_side_by_side(frame, x, middle, row_height, max_width, lines);
    }

    let mut top = middle - (height * shrink + gaps) / 2.0;
    let mut end = (x, middle, 0.0);
    for line in lines {
        let line = line.with_font_size(line.font_size * shrink).with_max_width(max_width);
        let baseline = top + line.font_size * (0.5 + BASELINE_DROP);
        end = (x + line.draw(frame, x, baseline), baseline, line.font_size);
        top += line.font_size + LINE_GAP;
    }
    end
}

/// The first line gives way to the others
fn draw_side_by_side(
    frame: &mut OverlayFrame,
    x: f32,
    middle: f32,
    row_height: f32,
    max_width: f32,
    lines: &[TextLine],
) -> (f32, f32, f32) {
    let lines: Vec<_> = lines
        .iter()
        .map(|line| line.with_font_size(line.font_size.min(row_height)))
        .collect();
    let gap = |line: &TextLine| line.font_size * INLINE_GAP;
    let others: f32 = lines[1..]
        .iter()
        .map(|line| frame.measure_text_styled(line.text, line.font_size, line.bold, false).0 + gap(line))
        .sum();
    let mut end = (x, middle, 0.0);
    for (i, line) in lines.iter().enumerate() {
        let start = if i == 0 { x } else { end.0 + gap(line) };
        let room = if i == 0 {
            max_width - others
        } else {
            x + max_width - start
        };
        let baseline = middle + line.font_size * BASELINE_DROP;
        end = (
            start + line.with_max_width(room).draw(frame, start, baseline),
            baseline,
            line.font_size,
        );
    }
    end
}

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
