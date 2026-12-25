//! `AnyOf` recurses into its children and sums their hits, so one modifier (and one ICD slot) can react
//! to several event kinds.

use baras_types::{ChargeDirection, Trigger};
use chrono::NaiveDateTime;

use crate::dsl::{AbilitySelector, EffectSelector};
use crate::intern::{IStr, resolve};
use crate::signal::GameSignal;

/// `(effect_id, target_id) → (old_charges, new_charges)` snapshots for this batch.
pub(super) type ChargeSnapshot = ((i64, i64), u8, u8);

pub(super) struct Hit {
    /// Procs and ICDs are measured in log time, never `now`.
    pub at: NaiveDateTime,
    /// Duration-adjust scale (1.0 unless `ResourceSpent` with `per_amount > 0`).
    pub scale: f32,
}

pub(super) fn collect_hits(
    trigger: &Trigger,
    requires_crit: bool,
    eid: i64,
    signals: &[GameSignal],
    charge_snapshots: &[ChargeSnapshot],
    out: &mut Vec<Hit>,
) {
    if let Trigger::AnyOf { conditions } = trigger {
        for c in conditions {
            collect_hits(c, requires_crit, eid, signals, charge_snapshots, out);
        }
        return;
    }
    out.extend(signals.iter().filter_map(|signal| {
        Some(Hit {
            at: signal.timestamp(),
            scale: hit_scale(trigger, requires_crit, eid, signal, charge_snapshots)?,
        })
    }));
}

/// `None` for no hit on `eid`. `SelfChargesChanged` is handled on the ModifyCharges path, not here.
fn hit_scale(
    trigger: &Trigger,
    requires_crit: bool,
    eid: i64,
    signal: &GameSignal,
    charge_snapshots: &[ChargeSnapshot],
) -> Option<f32> {
    use GameSignal as S;

    let any_ability = |abilities: &[AbilitySelector], id: i64, name: IStr| {
        abilities.is_empty() || abilities.iter().any(|a| a.matches(id as u64, Some(resolve(name))))
    };
    let one_effect = |effects: &[EffectSelector], id: i64, name: IStr| {
        effects.iter().any(|e| e.matches(id as u64, Some(resolve(name))))
    };
    let hit = match (trigger, signal) {
        (Trigger::ResourceSpent { per_amount }, S::ResourceSpent { source, amount, .. }) => {
            let scale = if *per_amount > 0.0 { amount / per_amount } else { 1.0 };
            return (source.id == eid).then_some(scale);
        }
        (Trigger::KillingBlow, S::EntityDeath { killer_id, .. }) => *killer_id == eid,
        (
            Trigger::AbilityCast { abilities, .. },
            S::AbilityActivated {
                ability_id,
                ability_name,
                source,
                ..
            },
        ) => !requires_crit && source.id == eid && any_ability(abilities, *ability_id, *ability_name),
        (
            Trigger::DamageTaken {
                abilities, mitigation, ..
            }
            | Trigger::DamageDealt {
                abilities, mitigation, ..
            },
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
            let holder = match trigger {
                Trigger::DamageDealt { .. } => source,
                _ => target,
            };
            holder.id == eid
                && any_ability(abilities, *ability_id, *ability_name)
                && (mitigation.is_empty() || mitigation.iter().any(|m| m.defense_type_id() == *defense_type_id))
                && (!requires_crit || *is_crit)
        }
        (
            Trigger::HealingTaken { abilities, .. } | Trigger::HealingDealt { abilities, .. },
            S::HealingDone {
                ability_id,
                ability_name,
                source,
                target,
                is_crit,
                ..
            },
        ) => {
            let holder = match trigger {
                Trigger::HealingDealt { .. } => source,
                _ => target,
            };
            holder.id == eid && any_ability(abilities, *ability_id, *ability_name) && (!requires_crit || *is_crit)
        }
        (
            Trigger::EffectApplied { effects, .. },
            S::EffectApplied {
                effect_id,
                effect_name,
                target,
                ..
            },
        )
        | (
            Trigger::EffectRemoved { effects, .. },
            S::EffectRemoved {
                effect_id,
                effect_name,
                target,
                ..
            },
        ) => target.id == eid && one_effect(effects, *effect_id, *effect_name),
        (
            Trigger::ChargesChanged { effects, direction },
            S::EffectChargesChanged {
                effect_id,
                effect_name,
                target,
                ..
            },
        ) => {
            target.id == eid
                && (effects.is_empty() || one_effect(effects, *effect_id, *effect_name))
                && direction.is_none_or(|direction| {
                    charge_snapshots.iter().any(|(key, old, new)| {
                        *key == (*effect_id, target.id) && direction_matches(direction, *old, *new)
                    })
                })
        }
        _ => false,
    };
    hit.then_some(1.0)
}

/// Non-self triggers never match here.
pub(super) fn matches_self_charges(trigger: &Trigger, old: u8, new: u8) -> bool {
    match trigger {
        Trigger::SelfChargesChanged { direction } => direction.is_none_or(|d| direction_matches(d, old, new)),
        Trigger::AnyOf { conditions } => conditions.iter().any(|c| matches_self_charges(c, old, new)),
        _ => false,
    }
}

fn direction_matches(dir: ChargeDirection, old: u8, new: u8) -> bool {
    match dir {
        ChargeDirection::Increased => new > old,
        ChargeDirection::Decreased => new < old,
        ChargeDirection::Neutral => new == old,
    }
}
