//! Row sizing of the metric overlays, shared by the renderer and the settings
//! page so both agree on how many rows a window holds.

use super::settings::OverlaySettings;
use crate::appearance::OverlayAppearanceConfig;
use crate::frame_style::MAX_BORDER_WIDTH;
use crate::{MAX_BAR_GAP, MetricType};

/// Base layout values (at 100% scale)
const BASE_BAR_HEIGHT: f32 = 20.0;
const BASE_SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 14.0;
/// Line between friendly and enemy players
pub const DIVIDER_THICKNESS: f32 = 2.0;
/// Unscaled gap between the window edge and list content, before the border
pub const EDGE_MARGIN: f32 = 2.0;

/// Height a list header uses: title, separator and trailing gap
pub fn header_height(font_size: f32, spacing: f32, scale: f32) -> f32 {
    font_size + spacing + 2.0 + spacing + 4.0 * scale
}

/// Rows of `row` height with `gap` between them that fit `available`, in 1..=cap
pub fn rows_that_fit(available: f32, row: f32, gap: f32, cap: usize) -> usize {
    let fit = ((available + gap) / (row + gap)).floor().max(0.0) as usize;
    fit.clamp(1, cap.max(1))
}

/// Heights and font sizes of a metric overlay at one scale
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricSizes {
    pub title_font_size: f32,
    pub title_height: f32,
    pub font_size: f32,
    pub bar_height: f32,
    /// Around the separators of title, footer and factions, whatever the bar gap
    pub spacing: f32,
    pub divider_height: f32,
    pub footer_height: f32,
}

impl MetricSizes {
    /// The title ignores the font scale
    pub fn new(scale: f32, font_scale: f32, show_header: bool, show_footer: bool) -> Self {
        let spacing = BASE_SPACING * scale;
        let title_font_size = BASE_FONT_SIZE * scale;
        let font_size = BASE_FONT_SIZE * font_scale * scale;
        Self {
            title_font_size,
            title_height: if show_header {
                header_height(title_font_size, spacing, scale)
            } else {
                0.0
            },
            font_size,
            bar_height: BASE_BAR_HEIGHT * scale,
            spacing,
            divider_height: spacing * 2.0 + DIVIDER_THICKNESS,
            footer_height: if show_footer {
                2.0 + spacing + font_size + 6.0 * scale
            } else {
                0.0
            },
        }
    }

    /// Height a window leaves for bars; the footer's place is always kept
    pub fn available_height(&self, window_height: f32, edge_margin: f32) -> f32 {
        window_height - edge_margin * 2.0 - self.title_height - self.footer_height
    }
}

impl OverlaySettings {
    /// Sizes, edge margin and bar gap one metric overlay draws with
    fn metric_geometry(&self, key: &str, a: &OverlayAppearanceConfig) -> Option<(MetricSizes, f32, f32)> {
        MetricType::from_config_key(key)?;
        let style = self.frame_style_for(key);
        let sizes = MetricSizes::new(
            self.list_scale(key)?,
            style.font_scale.clamp(0.3, 3.0),
            a.show_header,
            a.show_footer,
        );
        let edge_margin = EDGE_MARGIN + style.border_width.clamp(0.0, MAX_BORDER_WIDTH);
        let gap = a.bar_gap.unwrap_or(self.metric_bar_gap).clamp(0.0, MAX_BAR_GAP);
        Some((sizes, edge_margin, gap))
    }

    /// Metric overlays once had a row limit (Max Displayed) below what their
    /// window held. Such a window shrinks to the limit, so the overlay shows
    /// the same rows now that its window alone sets them.
    /// Idempotent: the legacy field is consumed and never written back.
    pub(super) fn migrate_max_entries(&mut self) {
        for a in self.default_appearances.values_mut() {
            a.legacy_max_entries = None;
        }
        for key in MetricType::keys() {
            let Some(a) = self.appearances.get_mut(key) else {
                continue;
            };
            let Some(max) = a.legacy_max_entries.take() else {
                continue;
            };
            let (max, a) = (max as usize, a.clone());
            let Some((sizes, edge_margin, gap)) = self.metric_geometry(key, &a) else {
                continue;
            };
            let Some(position) = self.positions.get_mut(key) else {
                continue;
            };
            let available = sizes.available_height(position.height as f32, edge_margin);
            if rows_that_fit(available, sizes.bar_height, gap, usize::MAX) > max {
                let rows = max.max(1) as f32;
                let bars = rows * sizes.bar_height + (rows - 1.0) * gap;
                let chrome = position.height as f32 - available;
                position.height = (chrome + bars).ceil() as u32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_window_shrinks_to_its_old_row_limit() {
        let old = "[scales]\ndps = 1.0\nhps = 1.0\n[positions.dps]\nx = 0\ny = 0\nwidth = 280\nheight = 900\nmonitor_id = \"m\"\n[positions.hps]\nx = 0\ny = 0\nwidth = 280\nheight = 200\nmonitor_id = \"m\"\n[appearances.dps]\nmax_entries = 8\n[appearances.hps]\nmax_entries = 8\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        let fits = |s: &OverlaySettings, key: &str| {
            let a = s.appearances[key].clone();
            let (sizes, edge, gap) = s.metric_geometry(key, &a).unwrap();
            let available = sizes.available_height(s.positions[key].height as f32, edge);
            rows_that_fit(available, sizes.bar_height, gap, usize::MAX)
        };
        assert_eq!(fits(&s, "dps"), 8);
        // Already holding fewer than its limit: untouched
        assert_eq!(s.positions["hps"].height, 200);
        assert!(!toml::to_string(&s).unwrap().contains("max_entries"));
    }
}
