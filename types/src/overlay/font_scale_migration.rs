//! One-time move of the old per-overlay font scales into `FrameStyle::font_scale`.

use super::kind::MetricType;
use super::settings::OverlaySettings;

impl OverlaySettings {
    /// The most common old font scale becomes the global one (the metric overlays'
    /// shared value on a tie); every overlay that had another keeps it as an override,
    /// so each overlay draws its text at the size it had.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_font_scale(&mut self) {
        let metric_global = self.legacy_metric_font_scale.take();
        // A metric overlay without its own value followed the metric overlays' shared one
        let metric: Vec<(&str, Option<f32>)> = MetricType::keys()
            .chain(["challenges"])
            .map(|k| {
                let a = self.appearances.get_mut(k);
                (k, a.and_then(|a| a.overrides.legacy_font_scale.take()))
            })
            .collect();
        let own = [
            ("personal", self.personal_overlay.legacy_font_scale.take()),
            ("boss_health", self.boss_health.legacy_font_scale.take()),
            ("timers_a", self.timers_a_overlay.legacy_font_scale.take()),
            ("timers_b", self.timers_b_overlay.legacy_font_scale.take()),
            ("effects_a", self.effects_a.legacy_font_scale.take()),
            ("effects_b", self.effects_b.legacy_font_scale.take()),
            ("effects_c", self.effects_c.legacy_font_scale.take()),
            ("cooldowns", self.cooldown_tracker.legacy_font_scale.take()),
            ("cooldowns_b", self.cooldown_tracker_b.legacy_font_scale.take()),
            ("dot_tracker", self.dot_tracker.legacy_font_scale.take()),
            ("combat_time", self.combat_time.legacy_font_scale.take()),
            ("operation_timer", self.operation_timer.legacy_font_scale.take()),
            ("ability_cast", self.ability_cast.legacy_font_scale.take()),
            ("pvp_scorecard", self.pvp_scorecard.legacy_font_scale.take()),
            ("boss_priority", self.boss_priority.legacy_font_scale.take()),
        ];
        self.effects_overlay.legacy_font_scale = None;
        for a in self.default_appearances.values_mut() {
            a.overrides.legacy_font_scale = None;
        }
        let none = |v: &[(&str, Option<f32>)]| v.iter().all(|(_, s)| s.is_none());
        if metric_global.is_none() && none(&metric) && none(&own) {
            return;
        }

        let metric_global = metric_global.unwrap_or(1.0);
        let scales: Vec<(&str, f32)> = metric
            .into_iter()
            .map(|(k, s)| (k, s.unwrap_or(metric_global)))
            .chain(own.into_iter().map(|(k, s)| (k, s.unwrap_or(1.0))))
            .collect();
        let count = |s: f32| scales.iter().filter(|(_, o)| *o == s).count();
        let global = scales
            .iter()
            .map(|&(_, s)| s)
            .max_by_key(|&s| (count(s), s == metric_global))
            .unwrap_or(1.0);
        self.frame_style.font_scale = global;
        for (key, scale) in scales {
            if scale != global {
                self.frame_overrides.entry(key.to_string()).or_default().font_scale = Some(scale);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"
metric_font_scale = 1.2

[appearances.dps.overrides]
font_scale = 0.8

[appearances.hps]
bar_gradient = true

[timers_a_overlay]
font_scale = 1.5

[effects_a]
font_scale = 1.2

[boss_health]
show_target = true
"#;

    #[test]
    fn old_font_scales_keep_every_overlays_size() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        let scale = |s: &OverlaySettings, key: &str| s.frame_style_for(key).font_scale;

        // What each overlay drew with before
        let expected = [
            ("dps", 0.8),
            ("hps", 1.2),
            ("tps", 1.2),
            ("challenges", 1.2),
            ("timers_a", 1.5),
            ("timers_b", 1.0),
            ("effects_a", 1.2),
            ("boss_health", 1.0),
            ("personal", 1.0),
        ];
        for (key, value) in expected {
            assert_eq!(scale(&s, key), value, "{key}");
        }
        // Most overlays followed the metric value or 1.0; the larger group stays without overrides
        let global = s.frame_style.font_scale;
        assert!(global == 1.0 || global == 1.2);
        assert_eq!(s.frame_overrides["timers_a"].font_scale, Some(1.5));

        // Legacy fields are never written back, so a second load changes nothing
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("metric_font_scale"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        for (key, value) in expected {
            assert_eq!(scale(&again, key), value, "{key} after reload");
        }
        assert_eq!(again.frame_style.font_scale, global);
    }

    #[test]
    fn settings_without_old_font_scales_are_untouched() {
        let mut s: OverlaySettings = toml::from_str("[frame_style]\nfont_scale = 1.4\n").unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style.font_scale, 1.4);
        assert!(s.frame_overrides.values().all(|o| o.font_scale.is_none()));
    }
}
