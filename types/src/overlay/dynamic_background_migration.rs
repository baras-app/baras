use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};

impl OverlaySettings {
    /// Each overlay's own toggle and the metric option move into the style layers (global stays off).
    /// Idempotent: the legacy fields are never written back
    pub(super) fn migrate_dynamic_background(&mut self) {
        let metric = self.legacy_metric_dynamic_background.take();
        let meters: Vec<(&str, Option<bool>)> = MetricType::keys()
            .chain(["challenges"])
            .map(|key| {
                let own = self
                    .appearances
                    .get_mut(key)
                    .and_then(|a| a.overrides.legacy_dynamic_background.take());
                (key, own)
            })
            .collect();
        let own = [
            ("personal", self.personal_overlay.legacy_dynamic_background.take()),
            ("boss_health", self.boss_health.legacy_dynamic_background.take()),
            ("timers_a", self.timers_a_overlay.legacy_dynamic_background.take()),
            ("timers_b", self.timers_b_overlay.legacy_dynamic_background.take()),
            ("alerts", self.alerts_overlay.legacy_dynamic_background.take()),
            ("effects_a", self.effects_a.legacy_dynamic_background.take()),
            ("effects_b", self.effects_b.legacy_dynamic_background.take()),
            ("effects_c", self.effects_c.legacy_dynamic_background.take()),
            ("cooldowns", self.cooldown_tracker.legacy_dynamic_background.take()),
            ("cooldowns_b", self.cooldown_tracker_b.legacy_dynamic_background.take()),
            ("dot_tracker", self.dot_tracker.legacy_dynamic_background.take()),
            ("notes", self.notes_overlay.legacy_dynamic_background.take()),
            ("combat_time", self.combat_time.legacy_dynamic_background.take()),
            ("boss_priority", self.boss_priority.legacy_dynamic_background.take()),
            ("operation_timer", self.operation_timer.legacy_dynamic_background.take()),
            ("ability_cast", self.ability_cast.legacy_dynamic_background.take()),
            ("pvp_scorecard", self.pvp_scorecard.legacy_dynamic_background.take()),
        ];
        let global = self.frame_style.dynamic_background;
        let mut set = |key: &str, on: bool, below: bool| {
            if on != below {
                self.frame_overrides
                    .entry(key.to_string())
                    .or_default()
                    .dynamic_background = Some(on);
            }
        };
        let metric = metric.unwrap_or(global);
        set(METRIC_STYLE_KEY, metric, global);
        for (key, on) in meters {
            if let Some(on) = on {
                set(key, on, metric);
            }
        }
        for (key, on) in own {
            if let Some(on) = on {
                set(key, on, global);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"
metric_dynamic_background = true

[timers_a_overlay]
dynamic_background = true

[timers_b_overlay]
dynamic_background = false

[appearances.dps.overrides]
dynamic_background = false

[appearances.hps.overrides]
dynamic_background = true
"#;

    #[test]
    fn old_toggles_keep_their_look() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        let d = |key| s.frame_style_for(key).dynamic_background;
        assert!(!s.frame_style.dynamic_background);
        assert!(d("timers_a") && !d("timers_b") && !d("boss_health"));
        assert!(!d("dps") && d("hps") && d("tps") && d("challenges"));
        assert!(!s.frame_overrides.contains_key("timers_b"));
        assert!(!s.frame_overrides.contains_key("hps"));

        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("metric_dynamic_background"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }

    #[test]
    fn new_settings_get_no_overrides() {
        let mut s = OverlaySettings::default();
        s.migrate_legacy();
        assert!(s.frame_overrides.values().all(|o| o.dynamic_background.is_none()));
    }
}
