//! `AnyOf` recurses into its children and sums their hits, so one modifier (and one ICD slot) can react
//! to several event kinds.

use crate::game_time::GameTime;
use baras_types::{EffectModifier, Trigger};

use crate::signal::Signal;

/// A stack change of a game effect in this batch
pub(super) struct ChargeSnapshot {
    /// Effect and holder
    pub key: (i64, i64),
    pub old: u8,
    pub new: u8,
    /// Logged with the same timestamp as the application
    pub is_part_of_apply: bool,
}

pub(super) struct Hit {
    /// Procs and ICDs are measured in log time, never `now`.
    pub at: GameTime,
    /// Duration-adjust scale (1.0 unless `ResourceSpent` with `per_amount > 0`, or `per_stack`).
    pub scale: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Holders {
    pub caster: i64,
    /// Who has the effect
    pub holder: i64,
}

/// One modifier of a running effect against the lines of this batch
pub(super) struct Check<'a> {
    pub trigger: &'a Trigger,
    pub modifier: &'a EffectModifier,
    pub holders: Holders,
    /// Since when it runs, for an effect of the local player. A fight's end is only certain some seconds after the
    /// exit, so one started in between is not from that fight
    pub own_since: Option<GameTime>,
    pub signals: &'a [Signal],
    pub charge_snapshots: &'a [ChargeSnapshot],
}

impl Check<'_> {
    pub(super) fn hits(&self) -> Vec<Hit> {
        let mut out = Vec::new();
        self.collect(self.trigger, &mut out);
        out
    }

    fn collect(&self, trigger: &Trigger, out: &mut Vec<Hit>) {
        if let Trigger::AnyOf { conditions } = trigger {
            for c in conditions {
                self.collect(c, out);
            }
            return;
        }
        out.extend(self.signals.iter().filter_map(|signal| {
            Some(Hit {
                at: signal.timestamp(),
                scale: hit_scale(self, trigger, signal)?,
            })
        }));
    }
}

/// `None` for no hit on the holder. `SelfChargesChanged` is handled on the ModifyCharges path, not here.
fn hit_scale(check: &Check, trigger: &Trigger, signal: &Signal) -> Option<f32> {
    use Signal as S;
    let Holders { caster, holder: eid } = check.holders;
    let requires_crit = check.modifier.requires_crit;

    // Unlike everywhere else, a cast or heal without abilities means any
    let any_ability = trigger.abilities().is_empty();
    let hit = match (trigger, signal) {
        (Trigger::ResourceSpent { per_amount }, S::ResourceSpent { source, amount, .. }) => {
            let scale = if *per_amount > 0.0 { amount / per_amount } else { 1.0 };
            return (source.id == eid).then_some(scale);
        }
        (Trigger::CombatEnd, S::CombatEnded { timestamp, .. }) => {
            check.own_since.is_some_and(|since| since <= *timestamp)
        }
        (Trigger::KillingBlow, S::EntityDeath { killer_id, .. }) => *killer_id == Some(eid),
        (
            Trigger::AbilityCast { .. },
            S::AbilityActivated {
                ability_id,
                ability_name,
                source,
                ..
            },
        ) => {
            !requires_crit
                && source.id == eid
                && (any_ability || trigger.matches_ability(*ability_id as u64, Some(ability_name.as_str())))
        }
        (
            Trigger::DamageTaken { .. } | Trigger::DamageDealt { .. },
            S::DamageTaken {
                ability_id,
                ability_name,
                source,
                target,
                defense_type_id,
                is_crit,
                ..
            },
        ) => {
            let is_hit = if matches!(trigger, Trigger::DamageDealt { .. }) {
                source.id == eid || (source.id == caster && target.id == eid)
            } else {
                target.id == eid
            };
            is_hit
                && trigger.matches_damage_taken(*ability_id as u64, Some(ability_name.as_str()), *defense_type_id)
                && (!requires_crit || *is_crit)
        }
        (
            Trigger::HealingTaken { .. } | Trigger::HealingDealt { .. },
            S::HealingDone {
                ability_id,
                ability_name,
                source,
                target,
                is_crit,
                ..
            },
        ) => {
            let dealt = matches!(trigger, Trigger::HealingDealt { .. });
            let holder = if dealt { source } else { target };
            holder.id == eid
                && (any_ability || trigger.matches_healing_taken(*ability_id as u64, Some(ability_name.as_str())))
                && (!requires_crit || *is_crit)
        }
        (
            Trigger::EffectApplied { .. },
            S::EffectApplied {
                effect_id,
                effect_name,
                target,
                ..
            },
        ) => target.id == eid && trigger.matches_effect_applied(*effect_id as u64, Some(effect_name.as_str())),
        (
            Trigger::EffectRemoved { .. },
            S::EffectRemoved {
                effect_id,
                effect_name,
                target,
                ..
            },
        ) => target.id == eid && trigger.matches_effect_removed(*effect_id as u64, Some(effect_name.as_str())),
        (
            Trigger::ChargesChanged { .. },
            S::EffectChargesChanged {
                effect_id,
                effect_name,
                target,
                ..
            },
        ) => {
            let name = Some(effect_name.as_str());
            target.id == eid
                && check.charge_snapshots.iter().any(|change| {
                    change.key == (*effect_id, target.id)
                        && trigger.matches_charges_changed(*effect_id as u64, name, change.old, change.new)
                        // One gain logged twice counts once
                        && !(change.is_part_of_apply && check.trigger.matches_effect_applied(*effect_id as u64, name))
                })
        }
        _ => false,
    };
    let stacks = match signal {
        S::EffectApplied { charges, .. } => charges.unwrap_or(1).max(1),
        S::EffectChargesChanged { charges, .. } => *charges,
        _ => 1,
    };
    hit.then_some(if check.modifier.per_stack { stacks.into() } else { 1.0 })
}
