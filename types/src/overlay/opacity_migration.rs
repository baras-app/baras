//! One-time move of the old per-overlay background opacities into `frame_overrides`.

use serde::Deserialize;

use super::kind::MetricType;
use super::settings::OverlaySettings;

/// Pre-`frame_overrides` per-overlay opacities, flattened into `OverlaySettings`
/// so they read from their old keys; never written back
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyOpacities {
    metric_opacity: Option<u8>,
    personal_opacity: Option<u8>,
    boss_health_opacity: Option<u8>,
    #[serde(alias = "timer_opacity")]
    timers_a_opacity: Option<u8>,
    timers_b_opacity: Option<u8>,
    challenge_opacity: Option<u8>,
    alerts_opacity: Option<u8>,
    #[serde(alias = "personal_buffs_opacity")]
    effects_a_opacity: Option<u8>,
    #[serde(alias = "personal_debuffs_opacity")]
    effects_b_opacity: Option<u8>,
    effects_c_opacity: Option<u8>,
    cooldown_tracker_opacity: Option<u8>,
    cooldown_tracker_b_opacity: Option<u8>,
    dot_tracker_opacity: Option<u8>,
    notes_opacity: Option<u8>,
    combat_time_opacity: Option<u8>,
    operation_timer_opacity: Option<u8>,
    enemy_frames_opacity: Option<u8>,
    ability_cast_opacity: Option<u8>,
}

impl OverlaySettings {
    /// An overlay whose old opacity differed from the global one gets an override.
    /// The raid and legacy effects overlays never drew this background, so theirs are dropped.
    pub(super) fn migrate_opacities(&mut self) {
        let old = std::mem::take(&mut self.legacy_opacities);
        let global = self.frame_style.opacity;
        let single = [
            ("personal", old.personal_opacity),
            ("boss_health", old.boss_health_opacity),
            ("timers_a", old.timers_a_opacity),
            ("timers_b", old.timers_b_opacity),
            ("challenges", old.challenge_opacity),
            ("alerts", old.alerts_opacity),
            ("effects_a", old.effects_a_opacity),
            ("effects_b", old.effects_b_opacity),
            ("effects_c", old.effects_c_opacity),
            ("cooldowns", old.cooldown_tracker_opacity),
            ("cooldowns_b", old.cooldown_tracker_b_opacity),
            ("dot_tracker", old.dot_tracker_opacity),
            ("notes", old.notes_opacity),
            ("combat_time", old.combat_time_opacity),
            ("operation_timer", old.operation_timer_opacity),
            ("enemy_frames", old.enemy_frames_opacity),
            ("ability_cast", old.ability_cast_opacity),
        ];
        let legacy = MetricType::keys().map(|k| (k, old.metric_opacity)).chain(single);
        for (key, opacity) in legacy {
            if let Some(opacity) = opacity
                && opacity != global
            {
                self.frame_overrides.entry(key.to_string()).or_default().opacity = Some(opacity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_opacities_become_overrides_once() {
        let old = "timer_opacity = 120\nmetric_opacity = 80\nraid_opacity = 10\n\n[frame_style]\nopacity = 80\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_overrides["timers_a"].opacity, Some(120));
        // Same as global: no override; raid never drew it
        assert!(s.frame_overrides.get("dps").is_none_or(|o| o.opacity.is_none()));
        assert!(!s.frame_overrides.contains_key("raid"));

        let saved = toml::to_string(&s).unwrap();
        assert!(
            !saved.contains("timers_a_opacity") && !saved.contains("metric_opacity"),
            "{saved}"
        );
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }
}
