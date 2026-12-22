use super::settings::OverlaySettings;
use crate::Color;
use crate::frame_style::FrameStyleOverride;

/// The overlays with an old Bar Border setting, in the order `migrate_bar_border` reads them
pub(crate) const ICON_ROW_KEYS: [&str; 8] = [
    "timers_a",
    "timers_b",
    "effects_a",
    "effects_b",
    "effects_c",
    "cooldowns",
    "cooldowns_b",
    "dot_tracker",
];

/// Every overlay whose rows are an icon and a bar under one outline
pub(crate) fn icon_row_keys() -> impl Iterator<Item = &'static str> {
    ICON_ROW_KEYS.into_iter().chain(["timers_focus"])
}

/// The old Bar Border's stroke at 100% scale
pub(crate) const ROW_BORDER_WIDTH: f32 = 0.8;
pub(crate) const ROW_BORDER_COLOR: Color = [128, 128, 128, 255];

/// The Bar Outline override a new install gives icon rows
pub(crate) fn row_border(o: &mut FrameStyleOverride, width: f32, color: Color) {
    o.bar_outline = Some(width);
    o.bar_outline_color = Some(color);
}

impl OverlaySettings {
    /// Bar Border folded into Bar Outline: an overlay that had it gets an override of the same
    /// stroke (it scaled with the overlay, the outline does not). Idempotent
    pub(super) fn migrate_bar_border(&mut self) {
        let old: Vec<(&str, Option<bool>, Option<Color>)> = {
            let take = |show: &mut Option<bool>, color: &mut Option<Color>| (show.take(), color.take());
            let rows = [
                take(
                    &mut self.timers_a_overlay.legacy_show_border,
                    &mut self.timers_a_overlay.legacy_border_color,
                ),
                take(
                    &mut self.timers_b_overlay.legacy_show_border,
                    &mut self.timers_b_overlay.legacy_border_color,
                ),
                take(
                    &mut self.effects_a.legacy_show_border,
                    &mut self.effects_a.legacy_border_color,
                ),
                take(
                    &mut self.effects_b.legacy_show_border,
                    &mut self.effects_b.legacy_border_color,
                ),
                take(
                    &mut self.effects_c.legacy_show_border,
                    &mut self.effects_c.legacy_border_color,
                ),
                take(
                    &mut self.cooldown_tracker.legacy_show_border,
                    &mut self.cooldown_tracker.legacy_border_color,
                ),
                take(
                    &mut self.cooldown_tracker_b.legacy_show_border,
                    &mut self.cooldown_tracker_b.legacy_border_color,
                ),
                take(
                    &mut self.dot_tracker.legacy_show_border,
                    &mut self.dot_tracker.legacy_border_color,
                ),
            ];
            ICON_ROW_KEYS.iter().zip(rows).map(|(k, (s, c))| (*k, s, c)).collect()
        };
        for (key, show, color) in old {
            if show != Some(true) {
                continue;
            }
            let scale = self.scales.get(key).copied().unwrap_or(1.0);
            let width = (ROW_BORDER_WIDTH * scale * 10.0).round() / 10.0;
            let o = self.frame_overrides.entry(key.to_string()).or_default();
            row_border(o, width, color.unwrap_or(ROW_BORDER_COLOR));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_becomes_scaled_outline_override() {
        let mut s = OverlaySettings::default();
        s.frame_overrides.clear();
        s.scales.insert("timers_a".into(), 1.5);
        s.timers_a_overlay.legacy_show_border = Some(true);
        s.timers_a_overlay.legacy_border_color = Some([1, 2, 3, 255]);
        s.effects_a.legacy_show_border = Some(false);
        s.migrate_bar_border();
        let t = &s.frame_overrides["timers_a"];
        assert_eq!(t.bar_outline, Some(1.2));
        assert_eq!(t.bar_outline_color, Some([1, 2, 3, 255]));
        assert!(!s.frame_overrides.contains_key("effects_a"));
        assert!(s.timers_a_overlay.legacy_show_border.is_none());
        let again = s.clone();
        s.migrate_bar_border();
        assert_eq!(s.frame_overrides, again.frame_overrides);
    }

    #[test]
    fn new_install_keeps_icon_row_border() {
        let s = OverlaySettings::default();
        for key in ICON_ROW_KEYS {
            assert_eq!(s.frame_style_for(key).bar_outline, ROW_BORDER_WIDTH);
        }
    }
}
