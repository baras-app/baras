use baras_types::OverlayType;

use crate::types::{OverlayAppearanceConfig, OverlaySettings};

/// Its own options and its overrides of All Overlays; scale and position are kept
pub(super) fn reset_style(s: &mut OverlaySettings, key: &str) {
    let Some(kind) = OverlayType::from_config_key(key) else {
        return;
    };
    match kind {
        OverlayType::Metric(_) => {
            s.appearances
                .insert(key.to_string(), OverlayAppearanceConfig::default_for_type(key));
        }
        OverlayType::Challenges => {
            s.challenge_overlay = Default::default();
            s.appearances
                .insert(key.to_string(), OverlayAppearanceConfig::default_for_type(key));
        }
        OverlayType::Personal => s.personal_overlay = Default::default(),
        OverlayType::Raid => s.raid_overlay = Default::default(),
        OverlayType::BossHealth => s.boss_health = Default::default(),
        OverlayType::TimersA => s.timers_a_overlay = Default::default(),
        OverlayType::TimersB => s.timers_b_overlay = Default::default(),
        OverlayType::Alerts => s.alerts_overlay = Default::default(),
        OverlayType::EffectsA => s.effects_a = Default::default(),
        OverlayType::EffectsB => s.effects_b = Default::default(),
        OverlayType::EffectsC => s.effects_c = Default::default(),
        OverlayType::Cooldowns => s.cooldown_tracker = Default::default(),
        OverlayType::CooldownsB => s.cooldown_tracker_b = Default::default(),
        OverlayType::DotTracker => s.dot_tracker = Default::default(),
        OverlayType::Notes => s.notes_overlay = Default::default(),
        OverlayType::CombatTime => s.combat_time = Default::default(),
        OverlayType::OperationTimer => s.operation_timer = Default::default(),
        OverlayType::EnemyFrames => s.enemy_frames = Default::default(),
        OverlayType::AbilityCast => s.ability_cast = Default::default(),
        OverlayType::PvpScorecard => s.pvp_scorecard = Default::default(),
        OverlayType::BossPriority => s.boss_priority = Default::default(),
    }
    if !baras_types::uses_metric_layer(key)
        && let Some(a) = s.appearances.get_mut(key)
    {
        a.bar_gap = None;
    }
    s.frame_overrides.remove(key);
}
