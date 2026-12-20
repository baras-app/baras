//! One-time move of the old per-overlay font colors into `FrameStyle::text_color`.

use super::kind::MetricType;
use super::settings::OverlaySettings;
use crate::Color;
use crate::appearance::overlay_colors::WHITE;

impl OverlaySettings {
    /// The most common old font color becomes the global text color, so a
    /// preset applied to every overlay stays one value; the others become
    /// overrides. Labels that matched their overlay's text follow it from now on.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_text_color(&mut self) {
        let mut legacy: Vec<(&str, Option<Color>)> = MetricType::keys()
            .chain(["challenges"])
            .map(|k| (k, self.appearances.get_mut(k).and_then(|a| a.legacy_font_color.take())))
            .collect();
        let personal = self.personal_overlay.legacy_font_color.take();
        let pvp = self.pvp_scorecard.legacy_font_color.take();
        legacy.extend([
            ("personal", personal),
            ("pvp_scorecard", pvp),
            ("timers_a", self.timers_a_overlay.legacy_font_color.take()),
            ("timers_b", self.timers_b_overlay.legacy_font_color.take()),
            ("boss_health", self.boss_health.legacy_font_color.take()),
            ("dot_tracker", self.dot_tracker.legacy_font_color.take()),
            ("notes", self.notes_overlay.legacy_font_color.take()),
            ("combat_time", self.combat_time.legacy_font_color.take()),
            ("operation_timer", self.operation_timer.legacy_font_color.take()),
            ("ability_cast", self.ability_cast.legacy_font_color.take()),
        ]);
        self.effects_overlay.legacy_font_color = None;
        if legacy.iter().all(|(_, c)| c.is_none()) {
            return;
        }

        for (font, label) in [
            (personal, &mut self.personal_overlay.label_color),
            (pvp, &mut self.pvp_scorecard.label_color),
        ] {
            if *label == Some(font.unwrap_or(WHITE)) {
                *label = None;
            }
        }

        let colors: Vec<(&str, Color)> = legacy.into_iter().map(|(k, c)| (k, c.unwrap_or(WHITE))).collect();
        let count = |c: Color| colors.iter().filter(|(_, o)| *o == c).count();
        let global = colors
            .iter()
            .map(|&(_, c)| c)
            .max_by_key(|&c| (count(c), c == WHITE))
            .unwrap_or(WHITE);
        self.frame_style.text_color = global;
        for (key, color) in colors {
            if color != global {
                self.frame_overrides.entry(key.to_string()).or_default().text_color = Some(color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLD: Color = [255, 214, 80, 255];

    #[test]
    fn preset_color_on_every_overlay_becomes_the_global() {
        // What applying Parsec wrote, with one overlay changed afterwards
        let gold = "font_color = [255, 214, 80, 255]\n";
        let mut old = String::new();
        for key in MetricType::keys().chain(["challenges"]) {
            old += &format!("[appearances.{key}]\n{gold}");
        }
        for table in [
            "boss_health",
            "timers_a_overlay",
            "timers_b_overlay",
            "dot_tracker",
            "notes_overlay",
            "combat_time",
            "operation_timer",
        ] {
            old += &format!("[{table}]\n{gold}");
        }
        old += &format!("[personal_overlay]\n{gold}label_color = [255, 214, 80, 255]\n");
        old += &format!("[pvp_scorecard]\n{gold}label_color = [9, 9, 9, 255]\n");
        old += "[ability_cast]\nfont_color = [1, 2, 3, 255]\n";

        let mut s: OverlaySettings = toml::from_str(&old).unwrap();
        s.migrate_legacy();

        assert_eq!(s.frame_style.text_color, GOLD);
        assert_eq!(s.frame_style_for("ability_cast").text_color, [1, 2, 3, 255]);
        assert_eq!(s.frame_style_for("dps").text_color, GOLD);
        assert_eq!(s.frame_overrides.values().filter(|o| o.text_color.is_some()).count(), 1);
        assert_eq!(s.personal_overlay.label_color, None);
        assert_eq!(s.pvp_scorecard.label_color, Some([9, 9, 9, 255]));

        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("font_color"), "{saved}");
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_style, s.frame_style);
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }

    #[test]
    fn one_changed_overlay_becomes_an_override() {
        let mut s: OverlaySettings = toml::from_str(
            "[boss_health]\nfont_color = [200, 0, 0, 255]\n[combat_time]\nfont_color = [255, 255, 255, 255]\n",
        )
        .unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style.text_color, WHITE);
        assert_eq!(s.frame_style_for("boss_health").text_color, [200, 0, 0, 255]);
        assert_eq!(s.frame_overrides.values().filter(|o| o.text_color.is_some()).count(), 1);
    }

    #[test]
    fn untouched_settings_stay_white_without_overrides() {
        let mut s = OverlaySettings::default();
        s.migrate_legacy();
        assert_eq!(s.frame_style.text_color, WHITE);
        assert_eq!(s.frame_overrides, OverlaySettings::default().frame_overrides);
    }
}
