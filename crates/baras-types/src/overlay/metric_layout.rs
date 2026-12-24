/// At 100% scale
const BASE_BAR_HEIGHT: f32 = 20.0;
const BASE_SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 14.0;
pub const DIVIDER_THICKNESS: f32 = 2.0;
/// Unscaled, before the border
pub const EDGE_MARGIN: f32 = 2.0;

pub fn header_height(font_size: f32, spacing: f32, scale: f32) -> f32 {
    font_size + spacing + 2.0 + spacing + 4.0 * scale
}

/// In 1..=cap
pub fn rows_that_fit(available: f32, row: f32, gap: f32, cap: usize) -> usize {
    let fit = ((available + gap) / (row + gap)).floor().max(0.0) as usize;
    fit.clamp(1, cap.max(1))
}

/// Title and footer are each one row: a bar's height and gap
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricSizes {
    pub font_size: f32,
    pub bar_height: f32,
    pub title_height: f32,
    pub spacing: f32,
    pub divider_height: f32,
    pub footer_height: f32,
}

impl MetricSizes {
    /// `gap` is in flat pixels
    pub fn new(scale: f32, font_scale: f32, gap: f32, show_header: bool, show_footer: bool) -> Self {
        let spacing = BASE_SPACING * scale;
        let bar_height = BASE_BAR_HEIGHT * scale;
        let row = |shown: bool| if shown { bar_height + gap } else { 0.0 };
        Self {
            font_size: (BASE_FONT_SIZE * font_scale - 2.0) * scale,
            bar_height,
            title_height: row(show_header),
            spacing,
            divider_height: spacing * 2.0 + DIVIDER_THICKNESS,
            footer_height: row(show_footer),
        }
    }

    /// The footer's place is always kept
    pub fn available_height(&self, window_height: f32, edge_margin: f32) -> f32 {
        window_height - edge_margin * 2.0 - self.title_height - self.footer_height
    }
}
