//! One-time move of the old bar gradient options (a Gradient Bars toggle per
//! overlay, a strength for metric overlays) into `FrameStyle::bar_gradient`.

use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};
use crate::frame_style::DEFAULT_BAR_GRADIENT;

impl OverlaySettings {
    /// The global gradient becomes 0 (the old default of the toggled overlays)
    /// and the metric layer the old metric strength. An overlay whose bars drew
    /// another one (toggle on, or its own metric strength) gets it as its own
    /// override, so every bar keeps its look with as few overrides as possible.
    /// Idempotent: runs only while the global value is unset, and the legacy
    /// fields are consumed and never written back.
    pub(super) fn migrate_bar_gradient(&mut self) {
        let metric = self
            .legacy_metric_gradient_intensity
            .take()
            .unwrap_or(DEFAULT_BAR_GRADIENT);
        for a in self.default_appearances.values_mut() {
            a.legacy_bar_gradient = None;
            a.overrides.legacy_gradient_intensity = None;
        }
        // Metric bars had the gradient on unless turned off
        let meters: Vec<(&str, f32)> = MetricType::keys()
            .chain(["challenges"])
            .map(|key| {
                let a = self.appearances.get_mut(key);
                let (on, own) = a.map_or((None, None), |a| {
                    (
                        a.legacy_bar_gradient.take(),
                        a.overrides.legacy_gradient_intensity.take(),
                    )
                });
                (key, if on == Some(false) { 0.0 } else { own.unwrap_or(metric) })
            })
            .collect();
        // The other overlays had it off unless turned on, at the fixed strength
        let toggles = [
            ("timers_a", self.timers_a_overlay.legacy_bar_gradient.take()),
            ("timers_b", self.timers_b_overlay.legacy_bar_gradient.take()),
            ("effects_a", self.effects_a.legacy_bar_gradient.take()),
            ("effects_b", self.effects_b.legacy_bar_gradient.take()),
            ("effects_c", self.effects_c.legacy_bar_gradient.take()),
            ("cooldowns", self.cooldown_tracker.legacy_bar_gradient.take()),
            ("cooldowns_b", self.cooldown_tracker_b.legacy_bar_gradient.take()),
            ("dot_tracker", self.dot_tracker.legacy_bar_gradient.take()),
            ("boss_health", self.boss_health.legacy_bar_gradient.take()),
            ("boss_priority", self.boss_priority.legacy_bar_gradient.take()),
        ];
        self.effects_overlay.legacy_bar_gradient = None;
        if self.frame_style.bar_gradient >= 0.0 {
            return;
        }
        self.frame_style.bar_gradient = 0.0;
        let mut set = |key: &str, strength: f32| {
            self.frame_overrides.entry(key.to_string()).or_default().bar_gradient = Some(strength);
        };
        if metric != 0.0 {
            set(METRIC_STYLE_KEY, metric);
        }
        for (key, strength) in meters {
            if strength != metric {
                set(key, strength);
            }
        }
        for (key, on) in toggles {
            if on == Some(true) {
                set(key, DEFAULT_BAR_GRADIENT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"
metric_gradient_intensity = 0.2

[frame_style]
opacity = 80

[timers_a_overlay]
bar_gradient = true

[appearances.dps]
bar_gradient = false

[appearances.hps.overrides]
gradient_intensity = 0.32
"#;

    #[test]
    fn old_gradients_keep_their_look() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        let g = |key| s.frame_style_for(key).bar_gradient;
        assert_eq!(s.frame_style.bar_gradient, 0.0);
        assert_eq!(g("dps"), 0.0);
        assert_eq!(g("hps"), 0.32);
        // The old global metric strength, held by the metric layer
        assert_eq!(g("tps"), 0.2);
        assert_eq!(g("challenges"), 0.2);
        assert_eq!(s.frame_overrides[METRIC_STYLE_KEY].bar_gradient, Some(0.2));
        assert!(!s.frame_overrides.contains_key("tps"));
        // Toggled on: the fixed strength as its own override
        assert_eq!(g("timers_a"), DEFAULT_BAR_GRADIENT);
        assert_eq!(s.frame_overrides["timers_a"].bar_gradient, Some(DEFAULT_BAR_GRADIENT));
        // Default off: the global value, so no override
        assert_eq!(g("timers_b"), 0.0);
        assert_eq!(g("boss_health"), 0.0);
        assert!(!s.frame_overrides.contains_key("timers_b"));
        assert!(!s.frame_overrides.contains_key("boss_health"));

        // A second load changes nothing, even after the user resets an override
        let saved = toml::to_string(&s).unwrap();
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.frame_overrides.remove("timers_a");
        again.migrate_legacy();
        assert_eq!(again.frame_style_for("timers_a").bar_gradient, 0.0);
        assert_eq!(again.frame_style_for("dps").bar_gradient, 0.0);
    }

    #[test]
    fn new_settings_get_no_overrides() {
        let mut s = OverlaySettings::default();
        s.migrate_legacy();
        assert!(s.frame_overrides.values().all(|o| o.bar_gradient.is_none()));
        assert_eq!(s.frame_style.bar_gradient, DEFAULT_BAR_GRADIENT);
    }
}
