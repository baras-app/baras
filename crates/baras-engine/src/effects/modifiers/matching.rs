//! `AnyOf` recurses into its children and sums their hits, so one modifier (and one ICD slot) can react
//! to several event kinds.

use crate::game_time::GameTime;
use baras_types::Trigger;

use crate::signal::Signal;

/// `(effect_id, target_id) → (old_charges, new_charges)` snapshots for this batch.
pub(super) type ChargeSnapshot = ((i64, i64), u8, u8);

pub(super) struct Hit {
    /// Procs and ICDs are measured in log time, never `now`.
    pub at: GameTime,
    /// Duration-adjust scale (1.0 unless `ResourceSpent` with `per_amount > 0`).
    pub scale: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Holders {
    pub caster: i64,
    /// Who has the effect
    pub holder: i64,
}

pub(super) fn collect_hits(
    trigger: &Trigger,
    requires_crit: bool,
    holders: Holders,
    signals: &[Signal],
    charge_snapshots: &[ChargeSnapshot],
    out: &mut Vec<Hit>,
) {
    if let Trigger::AnyOf { conditions } = trigger {
        for c in conditions {
            collect_hits(c, requires_crit, holders, signals, charge_snapshots, out);
        }
        return;
    }
    out.extend(signals.iter().filter_map(|signal| {
        Some(Hit {
            at: signal.timestamp(),
            scale: hit_scale(trigger, requires_crit, holders, signal, charge_snapshots)?,
        })
    }));
}

/// `None` for no hit on the holder. `SelfChargesChanged` is handled on the ModifyCharges path, not here.
fn hit_scale(
    trigger: &Trigger,
    requires_crit: bool,
    holders: Holders,
    signal: &Signal,
    charge_snapshots: &[ChargeSnapshot],
) -> Option<f32> {
    use Signal as S;
    let Holders { caster, holder: eid } = holders;

    // Unlike everywhere else, a cast or heal without abilities means any
    let any_ability = trigger.abilities().is_empty();
    let hit = match (trigger, signal) {
        (Trigger::ResourceSpent { per_amount }, S::ResourceSpent { source, amount, .. }) => {
            let scale = if *per_amount > 0.0 { amount / per_amount } else { 1.0 };
            return (source.id == eid).then_some(scale);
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
                && charge_snapshots.iter().any(|(key, old, new)| {
                    *key == (*effect_id, target.id)
                        && trigger.matches_charges_changed(*effect_id as u64, name, *old, *new)
                })
        }
        _ => false,
    };
    hit.then_some(1.0)
}
