use std::collections::HashSet;

use super::*;

impl Trigger {
    /// `matches` judges each branch of an `any_of` alone, with that branch's own filters
    pub fn any_branch(&self, matches: &impl Fn(&Self) -> bool) -> bool {
        match self {
            Self::AnyOf { conditions } => conditions.iter().any(|branch| branch.any_branch(matches)),
            _ => matches(self),
        }
    }

    /// Itself unless it is an `any_of`
    pub fn branches(&self) -> Vec<&Self> {
        match self {
            Self::AnyOf { conditions } => conditions.iter().flat_map(Self::branches).collect(),
            _ => vec![self],
        }
    }

    /// The one that stands for an `any_of` where only one can: its icon, whose effect it is
    pub fn first_branch(&self) -> &Self {
        match self {
            Self::AnyOf { conditions } => conditions.first().map_or(self, Self::first_branch),
            _ => self,
        }
    }

    pub fn contains_combat_start(&self) -> bool {
        match self {
            Self::CombatStart => true,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.contains_combat_start()),
            _ => false,
        }
    }

    /// `None` = no source filter (any)
    pub fn source_filter(&self) -> Option<&EntityFilter> {
        match self {
            Self::AbilityCast { source, .. }
            | Self::EffectApplied { source, .. }
            | Self::EffectRemoved { source, .. }
            | Self::ChargesChanged { source, .. }
            | Self::DamageTaken { source, .. }
            | Self::DamageDealt { source, .. }
            | Self::HealingTaken { source, .. }
            | Self::HealingDealt { source, .. }
            | Self::ThreatModified { source, .. } => Some(source),
            _ => None,
        }
    }

    /// `None` = no target filter (any)
    pub fn target_filter(&self) -> Option<&EntityFilter> {
        match self {
            Self::AbilityCast { target, .. }
            | Self::EffectApplied { target, .. }
            | Self::EffectRemoved { target, .. }
            | Self::ChargesChanged { target, .. }
            | Self::DamageTaken { target, .. }
            | Self::DamageDealt { target, .. }
            | Self::HealingTaken { target, .. }
            | Self::HealingDealt { target, .. }
            | Self::ThreatModified { target, .. }
            | Self::TargetSet { target, .. } => Some(target),
            _ => None,
        }
    }

    pub fn source_filter_mut(&mut self) -> Option<&mut EntityFilter> {
        match self {
            Self::AbilityCast { source, .. }
            | Self::EffectApplied { source, .. }
            | Self::EffectRemoved { source, .. }
            | Self::ChargesChanged { source, .. }
            | Self::DamageTaken { source, .. }
            | Self::DamageDealt { source, .. }
            | Self::HealingTaken { source, .. }
            | Self::HealingDealt { source, .. }
            | Self::ThreatModified { source, .. } => Some(source),
            _ => None,
        }
    }

    pub fn target_filter_mut(&mut self) -> Option<&mut EntityFilter> {
        match self {
            Self::AbilityCast { target, .. }
            | Self::EffectApplied { target, .. }
            | Self::EffectRemoved { target, .. }
            | Self::ChargesChanged { target, .. }
            | Self::DamageTaken { target, .. }
            | Self::DamageDealt { target, .. }
            | Self::HealingTaken { target, .. }
            | Self::HealingDealt { target, .. }
            | Self::ThreatModified { target, .. }
            | Self::TargetSet { target, .. } => Some(target),
            _ => None,
        }
    }

    /// Empty for triggers without an ability list
    pub fn abilities(&self) -> &[AbilitySelector] {
        match self {
            Self::AbilityCast { abilities, .. }
            | Self::DamageTaken { abilities, .. }
            | Self::DamageDealt { abilities, .. }
            | Self::HealingTaken { abilities, .. }
            | Self::HealingDealt { abilities, .. }
            | Self::ThreatModified { abilities, .. }
            | Self::CastCanceled { abilities } => abilities,
            _ => &[],
        }
    }

    pub fn abilities_mut(&mut self) -> Option<&mut Vec<AbilitySelector>> {
        match self {
            Self::AbilityCast { abilities, .. }
            | Self::DamageTaken { abilities, .. }
            | Self::DamageDealt { abilities, .. }
            | Self::HealingTaken { abilities, .. }
            | Self::HealingDealt { abilities, .. }
            | Self::ThreatModified { abilities, .. }
            | Self::CastCanceled { abilities } => Some(abilities),
            _ => None,
        }
    }

    /// Empty for triggers without an effect list
    pub fn effects(&self) -> &[EffectSelector] {
        match self {
            Self::EffectApplied { effects, .. }
            | Self::EffectRemoved { effects, .. }
            | Self::ChargesChanged { effects, .. }
            | Self::TargetDied { effects } => effects,
            _ => &[],
        }
    }

    pub fn effects_mut(&mut self) -> Option<&mut Vec<EffectSelector>> {
        match self {
            Self::EffectApplied { effects, .. }
            | Self::EffectRemoved { effects, .. }
            | Self::ChargesChanged { effects, .. }
            | Self::TargetDied { effects } => Some(effects),
            _ => None,
        }
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // Unified Trigger Matching (used by timers, phases, and counters)
    // ═══════════════════════════════════════════════════════════════════════════

    pub fn matches_ability(&self, ability_id: u64, ability_name: Option<&str>) -> bool {
        match self {
            Self::AbilityCast { abilities, .. } => {
                // Empty list matches nothing
                !abilities.is_empty() && abilities.iter().any(|s| s.matches(ability_id, ability_name))
            }
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_ability(ability_id, ability_name)),
            _ => false,
        }
    }

    pub fn matches_effect_applied(&self, effect_id: u64, effect_name: Option<&str>) -> bool {
        match self {
            Self::EffectApplied { effects, .. } => {
                // Empty list matches nothing
                !effects.is_empty() && effects.iter().any(|s| s.matches(effect_id, effect_name))
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_effect_applied(effect_id, effect_name)),
            _ => false,
        }
    }

    pub fn is_about_charges_of(&self, effect_id: u64, effect_name: Option<&str>) -> bool {
        self.any_branch(&|branch| {
            matches!(branch, Self::ChargesChanged { effects, .. }
                if effects.iter().any(|s| s.matches(effect_id, effect_name)))
        })
    }

    pub fn matches_effect_removed(&self, effect_id: u64, effect_name: Option<&str>) -> bool {
        match self {
            Self::EffectRemoved { effects, .. } => {
                // Empty list matches nothing
                !effects.is_empty() && effects.iter().any(|s| s.matches(effect_id, effect_name))
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_effect_removed(effect_id, effect_name)),
            _ => false,
        }
    }

    /// `defense_type_id` is 0 for a normal hit
    pub fn matches_damage_taken(&self, ability_id: u64, ability_name: Option<&str>, defense_type_id: i64) -> bool {
        match self {
            Self::DamageTaken {
                abilities, mitigation, ..
            }
            | Self::DamageDealt {
                abilities, mitigation, ..
            } => {
                // Empty abilities = any
                if !abilities.is_empty() && !abilities.iter().any(|s| s.matches(ability_id, ability_name)) {
                    return false;
                }
                // Empty = any hit result
                mitigation.is_empty() || mitigation.iter().any(|m| m.defense_type_id() == defense_type_id)
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_damage_taken(ability_id, ability_name, defense_type_id)),
            _ => false,
        }
    }

    pub fn matches_healing_taken(&self, ability_id: u64, ability_name: Option<&str>) -> bool {
        match self {
            Self::HealingTaken { abilities, .. } | Self::HealingDealt { abilities, .. } => {
                !abilities.is_empty() && abilities.iter().any(|s| s.matches(ability_id, ability_name))
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_healing_taken(ability_id, ability_name)),
            _ => false,
        }
    }

    /// Empty `abilities` matches any ability
    pub fn matches_threat_modified(&self, ability_id: u64, ability_name: Option<&str>, value: f32) -> bool {
        match self {
            Self::ThreatModified {
                abilities,
                threat_value,
                ..
            } => {
                let ability_ok = abilities.is_empty() || abilities.iter().any(|s| s.matches(ability_id, ability_name));
                let value_ok = threat_value.is_none_or(|v| (v - value).abs() < 0.5);
                ability_ok && value_ok
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_threat_modified(ability_id, ability_name, value)),
            _ => false,
        }
    }

    pub fn is_any_phase_change(&self) -> bool {
        match self {
            Self::AnyPhaseChange => true,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.is_any_phase_change()),
            _ => false,
        }
    }

    pub fn matches_phase_entered(&self, phase_id: &str) -> bool {
        match self {
            Self::PhaseEntered {
                phase_id: trigger_phase,
            } => trigger_phase == phase_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_phase_entered(phase_id)),
            _ => false,
        }
    }

    pub fn matches_phase_ended(&self, phase_id: &str) -> bool {
        match self {
            Self::PhaseEnded {
                phase_id: trigger_phase,
            } => trigger_phase == phase_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_phase_ended(phase_id)),
            _ => false,
        }
    }

    /// Fires on arriving at the value, by increment or decrement
    pub fn matches_counter_reaches(&self, counter_id: &str, old_value: u32, new_value: u32) -> bool {
        match self {
            Self::CounterReaches {
                counter_id: trigger_counter,
                value,
            } => trigger_counter == counter_id && new_value == *value && old_value != *value,
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_counter_reaches(counter_id, old_value, new_value)),
            _ => false,
        }
    }

    pub fn matches_counter_changes(&self, counter_id: &str) -> bool {
        match self {
            Self::CounterChanges {
                counter_id: trigger_counter,
            } => trigger_counter == counter_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_counter_changes(counter_id)),
            _ => false,
        }
    }

    pub fn matches_charges_changed(
        &self,
        effect_id: u64,
        effect_name: Option<&str>,
        old_charges: u8,
        new_charges: u8,
    ) -> bool {
        match self {
            Self::ChargesChanged { effects, direction, .. } => {
                if !effects.is_empty() && !effects.iter().any(|s| s.matches(effect_id, effect_name)) {
                    return false;
                }
                match direction {
                    Some(ChargeDirection::Increased) => new_charges > old_charges,
                    Some(ChargeDirection::Decreased) => new_charges < old_charges,
                    Some(ChargeDirection::Neutral) => new_charges == old_charges,
                    None => true,
                }
            }
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_charges_changed(effect_id, effect_name, old_charges, new_charges)),
            _ => false,
        }
    }

    pub fn matches_self_charges_changed(&self, old_charges: u8, new_charges: u8) -> bool {
        match self {
            Self::SelfChargesChanged { direction } => match direction {
                Some(ChargeDirection::Increased) => new_charges > old_charges,
                Some(ChargeDirection::Decreased) => new_charges < old_charges,
                Some(ChargeDirection::Neutral) => new_charges == old_charges,
                None => true,
            },
            Self::AnyOf { conditions } => conditions
                .iter()
                .any(|c| c.matches_self_charges_changed(old_charges, new_charges)),
            _ => false,
        }
    }

    /// State check, not threshold crossing; callers dedup
    pub fn is_time_elapsed_met(&self, combat_secs: f32) -> bool {
        match self {
            Self::TimeElapsed { secs } => combat_secs >= *secs,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.is_time_elapsed_met(combat_secs)),
            _ => false,
        }
    }

    /// CombatStart counts as TimeElapsed { secs: 0 }; callers dedup
    pub fn is_combat_time_met(&self, combat_secs: f32) -> bool {
        match self {
            Self::CombatStart => combat_secs >= 0.0,
            Self::TimeElapsed { secs } => combat_secs >= *secs,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.is_combat_time_met(combat_secs)),
            _ => false,
        }
    }

    pub fn combat_time_threshold(&self) -> Option<f32> {
        match self {
            Self::CombatStart => Some(0.0),
            Self::TimeElapsed { secs } => Some(*secs),
            _ => None,
        }
    }

    /// One-shot threshold crossing, for phases
    pub fn matches_time_elapsed(&self, old_secs: f32, new_secs: f32) -> bool {
        match self {
            Self::TimeElapsed { secs } => old_secs < *secs && new_secs >= *secs,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_time_elapsed(old_secs, new_secs)),
            _ => false,
        }
    }

    pub fn matches_timer_expires(&self, timer_id: &str) -> bool {
        match self {
            Self::TimerExpires { timer_id: trigger_id } => trigger_id == timer_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_timer_expires(timer_id)),
            _ => false,
        }
    }

    pub fn matches_timer_started(&self, timer_id: &str) -> bool {
        match self {
            Self::TimerStarted { timer_id: trigger_id } => trigger_id == timer_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_timer_started(timer_id)),
            _ => false,
        }
    }

    pub fn matches_timer_canceled(&self, timer_id: &str) -> bool {
        match self {
            Self::TimerCanceled { timer_id: trigger_id } => trigger_id == timer_id,
            Self::AnyOf { conditions } => conditions.iter().any(|c| c.matches_timer_canceled(timer_id)),
            _ => false,
        }
    }

    pub fn contains_combat_end(&self) -> bool {
        match self {
            Self::CombatEnd => true,
            Self::AnyOf { conditions } => conditions.iter().any(Self::contains_combat_end),
            _ => false,
        }
    }

    /// Its hits come with a stack count, for `EffectModifier::per_stack`
    pub fn has_stacks(&self) -> bool {
        match self {
            Self::EffectApplied { .. } | Self::ChargesChanged { .. } | Self::SelfChargesChanged { .. } => true,
            Self::AnyOf { conditions } => conditions.iter().any(Self::has_stacks),
            _ => false,
        }
    }

    /// Its hits land on someone, for `EffectHolder::HitTarget`
    pub fn has_hit_target(&self) -> bool {
        match self {
            Self::DamageTaken { .. }
            | Self::DamageDealt { .. }
            | Self::HealingTaken { .. }
            | Self::HealingDealt { .. }
            | Self::EffectApplied { .. }
            | Self::EffectRemoved { .. } => true,
            Self::AnyOf { conditions } => conditions.iter().any(Self::has_hit_target),
            _ => false,
        }
    }

    /// Can start an effect. Not asked of an `any_of` but of its branches
    pub fn starts_effects(&self) -> bool {
        match self {
            Self::AbilityCast { .. }
            | Self::EffectApplied { .. }
            | Self::EffectRemoved { .. }
            | Self::ChargesChanged { .. }
            | Self::DamageTaken { .. }
            | Self::DamageDealt { .. }
            | Self::HealingTaken { .. }
            | Self::HealingDealt { .. }
            | Self::While => true,
            Self::HealthBelow { on, .. } => *on != EffectHolder::HitTarget,
            _ => false,
        }
    }

    /// The effects of every `target_died` in it
    pub fn died_with(&self) -> Vec<&EffectSelector> {
        match self {
            Self::TargetDied { effects } => effects.iter().collect(),
            Self::AnyOf { conditions } => conditions.iter().flat_map(Self::died_with).collect(),
            _ => Vec::new(),
        }
    }

    /// The abilities of every `cast_canceled` in it
    pub fn canceled_casts(&self) -> Vec<&AbilitySelector> {
        match self {
            Self::CastCanceled { abilities } => abilities.iter().collect(),
            Self::AnyOf { conditions } => conditions.iter().flat_map(Self::canceled_casts).collect(),
            _ => Vec::new(),
        }
    }

    pub fn collect_timer_refs(&self, out: &mut HashSet<String>) {
        match self {
            Self::TimerExpires { timer_id } | Self::TimerStarted { timer_id } | Self::TimerCanceled { timer_id } => {
                out.insert(timer_id.clone());
            }
            Self::AnyOf { conditions } => {
                for c in conditions {
                    c.collect_timer_refs(out);
                }
            }
            _ => {}
        }
    }
}
