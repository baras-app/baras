//! One-time fold of the Effects, Cooldowns, DOT tracker and Ability Cast icon size into Scale.

use super::effects::{DOT_ICON_SIZE, EFFECTS_ICON_SIZE, EffectsLayout};
use super::misc::ABILITY_CAST_ICON_SIZE;
use super::settings::OverlaySettings;

impl OverlaySettings {
    /// Icon size multiplied the rows on top of the scale. An overlay whose
    /// icon size was not the default gets it multiplied into its scale; where
    /// its text did not follow the icon size, its font scale is divided by
    /// it so text keeps its size.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_icon_size(&mut self) {
        let effects_text = |layout: EffectsLayout| layout != EffectsLayout::Bar;
        let sizes = [
            (
                "effects_a",
                self.effects_a.legacy_icon_size.take(),
                EFFECTS_ICON_SIZE,
                effects_text(self.effects_a.layout),
            ),
            (
                "effects_b",
                self.effects_b.legacy_icon_size.take(),
                EFFECTS_ICON_SIZE,
                effects_text(self.effects_b.layout),
            ),
            (
                "effects_c",
                self.effects_c.legacy_icon_size.take(),
                EFFECTS_ICON_SIZE,
                effects_text(self.effects_c.layout),
            ),
            (
                "cooldowns",
                self.cooldown_tracker.legacy_icon_size.take(),
                EFFECTS_ICON_SIZE,
                false,
            ),
            (
                "cooldowns_b",
                self.cooldown_tracker_b.legacy_icon_size.take(),
                EFFECTS_ICON_SIZE,
                false,
            ),
            (
                "dot_tracker",
                self.dot_tracker.legacy_icon_size.take(),
                DOT_ICON_SIZE,
                false,
            ),
            (
                "ability_cast",
                self.ability_cast.legacy_icon_size.take(),
                ABILITY_CAST_ICON_SIZE,
                false,
            ),
        ];
        for (key, size, base, text_follows_icon) in sizes {
            let Some(size) = size else { continue };
            let ratio = size as f32 / base;
            if ratio == 1.0 {
                continue;
            }
            if let Some(scale) = self.list_scale(key) {
                self.set_list_scale(key, scale * ratio);
            }
            if !text_follows_icon {
                let font_scale = (self.frame_style_for(key).font_scale / ratio).clamp(0.3, 3.0);
                self.frame_overrides.entry(key.to_string()).or_default().font_scale = Some(font_scale);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"
[scales]
effects_a = 1.0
cooldowns = 1.0
ability_cast = 1.0
dot_tracker = 1.0

[effects_a]
icon_size = 48

[cooldown_tracker]
icon_size = 64

[dot_tracker]
icon_size = 20

[ability_cast]
icon_size = 48
"#;

    #[test]
    fn icon_size_folds_into_scale() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        assert_eq!(s.scales["effects_a"], 1.5);
        // Icon layout text followed the icon size, so it keeps the global font scale
        assert!(
            s.frame_overrides
                .get("effects_a")
                .is_none_or(|o| o.font_scale.is_none())
        );
        assert_eq!(s.scales["cooldowns"], 2.0);
        assert_eq!(s.frame_style_for("cooldowns").font_scale, 0.5);
        assert_eq!(s.scales["ability_cast"], 2.0);
        assert_eq!(s.frame_style_for("ability_cast").font_scale, 0.5);
        // Default size: untouched
        assert_eq!(s.scales["dot_tracker"], 1.0);
        assert!(
            s.frame_overrides
                .get("dot_tracker")
                .is_none_or(|o| o.font_scale.is_none())
        );

        let saved = toml::to_string(&s).unwrap();
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        assert!(again.cooldown_tracker.legacy_icon_size.is_none());
        again.migrate_legacy();
        assert_eq!(again.scales, s.scales);
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }
}
