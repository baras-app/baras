//! Whether two definitions track the same thing: same trigger kind, a shared id, the same
//! kind of timer and people both can see.

use crate::dsl::EntityFilter;
use crate::effects::{AbilitySelector, DisplayTarget, EffectDefinition, EffectSelector};

/// Numeric ids of the trigger's effect or ability selectors
pub(super) fn trigger_ids(def: &EffectDefinition) -> Vec<u64> {
    let effects = def.trigger.effects().iter().filter_map(|s| match s {
        EffectSelector::Id(id) => Some(*id),
        EffectSelector::Name(_) => None,
    });
    let abilities = def.trigger.abilities().iter().filter_map(|s| match s {
        AbilitySelector::Id(id) => Some(*id),
        AbilitySelector::Name(_) => None,
    });
    effects.chain(abilities).collect()
}

/// Source and target of the trigger
pub(super) fn scope(def: &EffectDefinition) -> Option<[&EntityFilter; 2]> {
    Some([def.trigger.source_filter()?, def.trigger.target_filter()?])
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
        || def.displays_on(DisplayTarget::Cooldowns)
        || def.displays_on(DisplayTarget::CooldownsB)
}

/// On an overlay: some built-ins are on but shown nowhere until the user picks one
fn is_shown(def: &EffectDefinition) -> bool {
    !def.is_alert && def.display_targets.iter().any(|t| *t != DisplayTarget::None)
}

pub fn same_effect(a: &EffectDefinition, b: &EffectDefinition) -> bool {
    let share_discipline = || {
        a.disciplines.is_empty() || b.disciplines.is_empty() || a.disciplines.iter().any(|d| b.disciplines.contains(d))
    };
    let share_id = || {
        let ids = trigger_ids(b);
        trigger_ids(a).iter().any(|id| ids.contains(id))
    };
    let apart = || {
        scope(a)
            .zip(scope(b))
            .is_some_and(|([sa, ta], [sb, tb])| never_both(sa, sb) || never_both(ta, tb))
    };
    a.trigger.type_name() == b.trigger.type_name()
        && is_shown(a)
        && is_shown(b)
        && is_cooldown(a) == is_cooldown(b)
        && share_discipline()
        && share_id()
        && !apart()
}
