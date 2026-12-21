//! Entry heights of the boss health overlay, shared by the renderer and the
//! one-time move from Sized to Fit to a stored scale.

use super::boss_health::{BossHealthConfig, IconPosition};
use super::metric_layout::rows_that_fit;
use super::settings::OverlaySettings;

/// Base layout values (at 100% scale)
const BASE_READOUT_HEIGHT: f32 = 20.0;
pub const BOSS_ENTRY_SPACING: f32 = 8.0;
pub const BOSS_PADDING: f32 = 8.0;
const BASE_FONT_SIZE: f32 = 13.0 * 0.70;
/// Gap above and below a row of effect icons
pub const ICON_ROW_GAP: f32 = 3.0;

/// Heights of an entry's parts at a scale, squeezed vertically by `factor`
/// when more bosses are alive than fit
pub struct BossRows {
    pub font_size: f32,
    /// Name line and HP readout line
    pub bar: f32,
    /// Strip under the bar; 0 with every gutter element turned off
    pub gutter: f32,
    pub icon_size: f32,
    /// Height the icons take above or below the bar; 0 beside it or when off
    pub icon_row: f32,
}

impl BossRows {
    pub fn new(config: &BossHealthConfig, scale: f32, factor: f32) -> Self {
        let font_size = BASE_FONT_SIZE * scale * font_step(factor);
        let text_padding = 1.5 * scale * factor;
        let readout = BASE_READOUT_HEIGHT * scale * factor;
        let icon_size = readout * 0.72 * config.icon_scale.clamp(0.5, 2.0);
        let gutter = if config.show_target || config.show_hp_markers || config.show_shield {
            // Half rate, so the strip grows gently as its text scales up
            let growth = 1.0 + (lower_bar_scale(config) - 1.0) * 0.5;
            (font_size * 0.60 + text_padding * 2.0) * growth
        } else {
            0.0
        };
        let icon_row = if config.show_icons && is_icon_row(config.icon_position) {
            icon_size + ICON_ROW_GAP * 2.0
        } else {
            0.0
        };
        Self {
            font_size,
            bar: font_size * 0.79 + text_padding * 2.0 + readout,
            gutter,
            icon_size,
            icon_row,
        }
    }

    pub fn height(&self) -> f32 {
        self.bar + self.gutter + self.icon_row
    }
}

/// Bosses a window of `height` holds at `scale` before they squeeze
pub fn bosses_that_fit(config: &BossHealthConfig, scale: f32, height: f32) -> usize {
    let usable = height - BOSS_PADDING * scale * 2.0;
    let entry = BossRows::new(config, scale, 1.0).height();
    rows_that_fit(usable, entry, BOSS_ENTRY_SPACING * scale, usize::MAX)
}

/// The user's gutter text scale
pub fn lower_bar_scale(config: &BossHealthConfig) -> f32 {
    config.lower_bar_scale.clamp(0.5, 2.0)
}

/// Icons in a row above or below the bar, rather than beside it
pub fn is_icon_row(position: IconPosition) -> bool {
    matches!(position, IconPosition::Top | IconPosition::Bottom)
}

/// Quantize the vertical factor into discrete font steps so text size stays
/// put while entries are added or removed; bar geometry still scales smoothly.
fn font_step(factor: f32) -> f32 {
    [1.5, 1.25, 1.0, 0.85, 0.70]
        .into_iter()
        .find(|step| factor >= *step)
        .unwrap_or(0.55)
}

impl OverlaySettings {
    /// Boss health once stretched its bars so the Sized to Fit count filled
    /// the window. It now has a stored scale: the one at which that count
    /// fills the same window. Runs while no scale is stored, before
    /// `freeze_list_scales`.
    pub(super) fn migrate_boss_health_scale(&mut self) {
        /// Keeps float rounding from dropping the last boss
        const MARGIN: f32 = 0.999;
        let sized_for = self.boss_health.legacy_visible_bosses.take().unwrap_or(4).clamp(1, 7) as f32;
        if self.scales.contains_key("boss_health") {
            return;
        }
        // Every height grows in step with the scale, so the full stack at 100% gives it
        let entry = BossRows::new(&self.boss_health, 1.0, 1.0).height();
        let stack = BOSS_PADDING * 2.0 + sized_for * entry + (sized_for - 1.0) * BOSS_ENTRY_SPACING;
        let height = self.get_position("boss_health").height as f32;
        self.set_list_scale("boss_health", height / stack * MARGIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_window_keeps_its_bosses_at_matching_scale() {
        let old = "[boss_health]\nvisible_bosses = 2\n[positions.boss_health]\nx = 0\ny = 0\nwidth = 500\nheight = 300\nmonitor_id = \"m\"\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        let scale = s.list_scale("boss_health").unwrap();
        // The window still holds the two it was sized for
        assert_eq!(bosses_that_fit(&s.boss_health, scale, 300.0), 2);

        // Stored now: a second load changes nothing
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("visible_bosses"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.list_scale("boss_health"), Some(scale));
    }
}
