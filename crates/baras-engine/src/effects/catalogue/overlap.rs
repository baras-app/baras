//! Whether two definitions track the same thing: same trigger kind, a shared id, the same
//! kind of timer and people both can see.

use std::collections::HashSet;

use crate::dsl::{EntityFilter, Trigger};
use crate::effects::{AbilitySelector, DisplayTarget, EffectDefinition, EffectSelector};

/// Trigger kind and numeric ids for supported effect and ability selectors
pub fn trigger_ids(def: &EffectDefinition) -> Option<(&'static str, HashSet<u64>)> {
    let effect_ids = |sel: &[EffectSelector]| {
        sel.iter()
            .filter_map(|s| match s {
                EffectSelector::Id(id) => Some(*id),
                EffectSelector::Name(_) => None,
            })
            .collect()
    };
    let ability_ids = |sel: &[AbilitySelector]| {
        sel.iter()
            .filter_map(|s| match s {
                AbilitySelector::Id(id) => Some(*id),
                AbilitySelector::Name(_) => None,
            })
            .collect()
    };
    let ids = match &def.trigger {
        Trigger::EffectApplied { effects, .. } | Trigger::EffectRemoved { effects, .. } => effect_ids(effects),
        Trigger::AbilityCast { abilities, .. }
        | Trigger::DamageTaken { abilities, .. }
        | Trigger::DamageDealt { abilities, .. }
        | Trigger::HealingTaken { abilities, .. }
        | Trigger::HealingDealt { abilities, .. } => ability_ids(abilities),
        _ => return None,
    };
    Some((def.trigger.type_name(), ids))
}

/// Source and target of triggers `trigger_ids` knows
pub(super) fn scope(def: &EffectDefinition) -> Option<[&EntityFilter; 2]> {
    match &def.trigger {
        Trigger::EffectApplied { source, target, .. }
        | Trigger::EffectRemoved { source, target, .. }
        | Trigger::AbilityCast { source, target, .. }
        | Trigger::DamageTaken { source, target, .. }
        | Trigger::DamageDealt { source, target, .. }
        | Trigger::HealingTaken { source, target, .. }
        | Trigger::HealingDealt { source, target, .. } => Some([source, target]),
        _ => None,
    }
}

/// No entity can match both filters (only the local player is told apart)
fn never_both(a: &EntityFilter, b: &EntityFilter) -> bool {
    use EntityFilter::*;
    let excludes_me = |f: &EntityFilter| {
        matches!(
            f,
            OtherPlayers | AnyExceptLocal | AnyEnemyPlayer | AnyCompanion | Boss | NpcExceptBoss | AnyNpc
        )
    };
    matches!(a, LocalPlayer) && excludes_me(b) || matches!(b, LocalPlayer) && excludes_me(a)
}

/// A cooldown and the buff it starts often share their trigger
fn is_cooldown(def: &EffectDefinition) -> bool {
    def.cooldown_ready_secs > 0.0
        || def
            .display_targets
            .iter()
            .any(|t| matches!(t, DisplayTarget::Cooldowns | DisplayTarget::CooldownsB))
}

/// On an overlay: some built-ins are on but shown nowhere until the user picks one
fn is_shown(def: &EffectDefinition) -> bool {
    !def.is_alert && def.display_targets.iter().any(|t| *t != DisplayTarget::None)
}

pub fn same_effect(a: &EffectDefinition, b: &EffectDefinition) -> bool {
    let share_discipline =
        a.disciplines.is_empty() || b.disciplines.is_empty() || a.disciplines.iter().any(|d| b.disciplines.contains(d));
    if !is_shown(a) || !is_shown(b) || is_cooldown(a) != is_cooldown(b) || !share_discipline {
        return false;
    }
    if let (Some([sa, ta]), Some([sb, tb])) = (scope(a), scope(b))
        && (never_both(sa, sb) || never_both(ta, tb))
    {
        return false;
    }
    match (trigger_ids(a), trigger_ids(b)) {
        (Some((ka, ia)), Some((kb, ib))) => ka == kb && !ia.is_disjoint(&ib),
        _ => false,
    }
}
