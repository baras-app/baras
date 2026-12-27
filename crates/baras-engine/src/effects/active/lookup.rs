use std::collections::HashMap;

use crate::effects::{ActiveEffect, DefId, EffectKey, LoadedEffect};

/// The `single_instance_per_target` definitions of one game effect (e.g. `kolto_shell` + `kolto_shell_others`)
pub(in crate::effects) fn single_instance_group(matching: &[(DefId, &LoadedEffect)]) -> Vec<DefId> {
    matching
        .iter()
        .filter(|(_, def)| def.single_instance_per_target)
        .map(|(id, _)| *id)
        .collect()
}

/// From any source: the game keeps one instance per target. An ended one, kept until the next tick, only when none
/// is live.
pub(in crate::effects) fn single_instance<'a>(
    active_effects: &'a mut HashMap<EffectKey, ActiveEffect>,
    group: &[DefId],
    target_id: i64,
) -> Option<&'a mut ActiveEffect> {
    active_effects
        .iter_mut()
        .filter(|(k, e)| e.target_entity_id == target_id && group.contains(&k.def))
        .max_by_key(|(k, e)| {
            let newest = (e.last_refreshed_at, e.applied_at);
            (!e.is_removed(), newest, e.source_entity_id, k.def)
        })
        .map(|(_, e)| e)
}

/// A merged single instance keeps the original caster's key, which may not match the line's source.
pub(in crate::effects) fn keyed_or_single_instance<'a>(
    active_effects: &'a mut HashMap<EffectKey, ActiveEffect>,
    key: &EffectKey,
    group: &[DefId],
    target_id: i64,
) -> Option<&'a mut ActiveEffect> {
    if active_effects.contains_key(key) {
        active_effects.get_mut(key)
    } else if group.contains(&key.def) {
        single_instance(active_effects, group, target_id)
    } else {
        None
    }
}
