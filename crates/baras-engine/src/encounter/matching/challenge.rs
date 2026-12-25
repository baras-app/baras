use hashbrown::HashMap;

use crate::encounter::roster::NpcInfo;

use super::EntityFilterMatching;
use crate::dsl::{ChallengeCondition, ChallengeDefinition, EntityDefinition};

// ═══════════════════════════════════════════════════════════════════════════
// Matching Context
// ═══════════════════════════════════════════════════════════════════════════

/// Built per event, so it must not allocate.
#[derive(Debug, Clone, Copy)]
pub struct ChallengeContext<'a> {
    pub current_phase: Option<&'a str>,

    pub counters: &'a HashMap<String, u32>,

    pub npcs: &'a HashMap<i64, NpcInfo>,

    pub boss_npc_ids: &'a [i64],
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EntityInfo {
    pub entity_id: i64,

    pub name: &'static str,

    pub is_player: bool,

    pub is_local_player: bool,

    pub is_current_target: bool,

    pub npc_id: Option<i64>,
}

#[cfg(test)]
impl EntityInfo {
    pub(crate) fn player(entity_id: i64, name: &'static str, is_local: bool) -> Self {
        Self {
            entity_id,
            name,
            is_player: true,
            is_local_player: is_local,
            is_current_target: false,
            npc_id: None,
        }
    }

    pub(crate) fn npc(entity_id: i64, name: &'static str, npc_id: i64) -> Self {
        Self {
            entity_id,
            name,
            is_player: false,
            is_local_player: false,
            is_current_target: false,
            npc_id: Some(npc_id),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Condition Matching
// ═══════════════════════════════════════════════════════════════════════════

pub(crate) trait ChallengeConditionExt {
    fn matches(
        &self,
        ctx: &ChallengeContext,
        entities: &[EntityDefinition],
        source: Option<&EntityInfo>,
        target: Option<&EntityInfo>,
        ability_id: Option<u64>,
        effect_id: Option<u64>,
    ) -> bool;
}

impl ChallengeConditionExt for ChallengeCondition {
    fn matches(
        &self,
        ctx: &ChallengeContext,
        entities: &[EntityDefinition],
        source: Option<&EntityInfo>,
        target: Option<&EntityInfo>,
        ability_id: Option<u64>,
        effect_id: Option<u64>,
    ) -> bool {
        match self {
            ChallengeCondition::Phase { phase_ids } => {
                ctx.current_phase.is_some_and(|p| phase_ids.iter().any(|id| id == p))
            }

            ChallengeCondition::Source { matcher } => source.is_some_and(|s| {
                matcher.matches_challenge(
                    entities,
                    s.is_player,
                    s.is_local_player,
                    s.is_current_target,
                    s.name,
                    s.npc_id,
                    ctx.boss_npc_ids,
                )
            }),

            ChallengeCondition::Target { matcher } => target.is_some_and(|t| {
                matcher.matches_challenge(
                    entities,
                    t.is_player,
                    t.is_local_player,
                    t.is_current_target,
                    t.name,
                    t.npc_id,
                    ctx.boss_npc_ids,
                )
            }),

            ChallengeCondition::Ability { ability_ids } => ability_id.is_some_and(|id| ability_ids.contains(&id)),

            ChallengeCondition::Effect { effect_ids } => effect_id.is_some_and(|id| effect_ids.contains(&id)),

            ChallengeCondition::Counter {
                counter_id,
                operator,
                value,
            } => {
                let current = ctx.counters.get(counter_id).copied().unwrap_or(0);
                operator.evaluate(current, *value)
            }

            ChallengeCondition::BossHpRange { min_hp, max_hp, npc_id } => {
                // Without an id: the encounter's bosses. The dead ones count only once none is left, for the hits
                // that land after the kill.
                let candidates = || {
                    ctx.npcs.values().filter(move |npc| match npc_id {
                        Some(id) => npc.class_id == *id,
                        None => ctx.boss_npc_ids.contains(&npc.class_id),
                    })
                };
                let any_alive = candidates().any(|npc| !npc.is_dead);
                candidates().filter(|npc| !any_alive || !npc.is_dead).any(|npc| {
                    let hp = npc.hp_percent();
                    min_hp.is_none_or(|min| hp >= min) && max_hp.is_none_or(|max| hp <= max)
                })
            }
        }
    }
}

pub(crate) trait ChallengeDefinitionExt {
    fn matches(
        &self,
        ctx: &ChallengeContext,
        entities: &[EntityDefinition],
        source: Option<&EntityInfo>,
        target: Option<&EntityInfo>,
        ability_id: Option<u64>,
        effect_id: Option<u64>,
    ) -> bool;
}

impl ChallengeDefinitionExt for ChallengeDefinition {
    fn matches(
        &self,
        ctx: &ChallengeContext,
        entities: &[EntityDefinition],
        source: Option<&EntityInfo>,
        target: Option<&EntityInfo>,
        ability_id: Option<u64>,
        effect_id: Option<u64>,
    ) -> bool {
        if self.conditions.is_empty() {
            return true;
        }

        self.conditions
            .iter()
            .all(|c| c.matches(ctx, entities, source, target, ability_id, effect_id))
    }
}
