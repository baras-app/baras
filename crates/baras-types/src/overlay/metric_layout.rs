/// At 100% scale
const BASE_BAR_HEIGHT: f32 = 20.0;
const BASE_SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 14.0;
pub const DIVIDER_THICKNESS: f32 = 2.0;
/// Rows shrunk to fit the window stop here
const MIN_FITTED_BAR_HEIGHT: f32 = 16.0;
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

    /// Share of these sizes at which `rows` fit in `available` (≤ 1). Title and footer shrink with the bars
    pub fn fit(&self, available: f32, rows: usize, gap: f32, divided: bool) -> f32 {
        let (scaled_divider, flat_divider) = if divided {
            (self.spacing * 2.0, DIVIDER_THICKNESS)
        } else {
            (0.0, 0.0)
        };
        let room = available - flat_divider - rows.saturating_sub(1) as f32 * gap;
        let extra_rows = [self.title_height, self.footer_height]
            .into_iter()
            .filter(|h| *h > 0.0)
            .count() as f32;
        let bars = (rows as f32 + extra_rows) * self.bar_height + scaled_divider;
        if rows == 0 || rows as f32 * self.bar_height + scaled_divider <= room {
            return 1.0;
        }
        // `available` already leaves out the full-size title and footer bars; a hair under exact keeps the last row
        let fitted = (room + extra_rows * self.bar_height) / bars * 0.9999;
        fitted.max(MIN_FITTED_BAR_HEIGHT / self.bar_height).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_rows_all_fit_until_the_minimum_bar_height() {
        let (gap, margin) = (2.0, 3.0);
        let at = |scale| MetricSizes::new(scale, 1.0, gap, true, true);
        let rows_at = |height: f32, divided| {
            let full = at(1.5);
            let fit = full.fit(full.available_height(height, margin), 16, gap, divided);
            let sizes = at(1.5 * fit);
            let divider = if divided { sizes.divider_height } else { 0.0 };
            let available = sizes.available_height(height, margin) - divider;
            (
                fit,
                sizes.bar_height,
                rows_that_fit(available, sizes.bar_height, gap, 16),
            )
        };
        assert_eq!(rows_at(700.0, false).0, 1.0);
        for divided in [false, true] {
            let (fit, _, rows) = rows_at(400.0, divided);
            assert!(fit < 1.0);
            assert_eq!(rows, 16);
        }
        let (_, bar_height, rows) = rows_at(200.0, false);
        assert!((bar_height - 16.0).abs() < 0.01);
        assert!(rows < 16);
    }
}
