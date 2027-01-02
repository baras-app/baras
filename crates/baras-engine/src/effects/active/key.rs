use baras_types::TrackedPer;

use crate::effects::DefId;

/// Source is part of the key so two healers' Kolto Shells on one target don't
/// collide. `None` drops an axis for `TrackedPer`; not 0, since target 0 is
/// a real log value (AoE / no target).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub def: DefId,
    pub source_entity_id: Option<i64>,
    pub target_entity_id: Option<i64>,
}

impl EffectKey {
    /// Used for both storage and lookup so they always agree.
    pub(crate) fn new(def: DefId, scope: TrackedPer, source_entity_id: i64, target_entity_id: i64) -> Self {
        let (s, t) = match scope {
            TrackedPer::Both => (Some(source_entity_id), Some(target_entity_id)),
            TrackedPer::Source => (Some(source_entity_id), None),
            TrackedPer::Target => (None, Some(target_entity_id)),
        };
        Self {
            def,
            source_entity_id: s,
            target_entity_id: t,
        }
    }
}
