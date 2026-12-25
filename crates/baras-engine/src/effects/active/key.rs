use baras_types::RefreshScope;

use crate::effects::DefId;

/// Source is part of the key so two healers' Kolto Shells on one target don't
/// collide. `None` drops an axis for `RefreshScope`; not 0, since target 0 is
/// a real log value (AoE / no target).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub def: DefId,
    pub source_entity_id: Option<i64>,
    pub target_entity_id: Option<i64>,
}

impl EffectKey {
    /// Used for both storage and lookup so they always agree.
    pub(crate) fn for_scope(def: DefId, scope: RefreshScope, source_entity_id: i64, target_entity_id: i64) -> Self {
        let (s, t) = match scope {
            RefreshScope::Both => (Some(source_entity_id), Some(target_entity_id)),
            RefreshScope::Source => (Some(source_entity_id), None),
            RefreshScope::Target => (None, Some(target_entity_id)),
        };
        Self {
            def,
            source_entity_id: s,
            target_entity_id: t,
        }
    }
}
