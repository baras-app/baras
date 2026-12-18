use std::sync::Arc;

use arrow::array::ArrowNativeTypeOp;
use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};

use crate::combat_log::{CombatEvent, Entity, EntityType, Position};
use crate::context::IStr;
use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::{ContentType, effect_id, effect_type_id, lookup_boss};
use crate::is_boss;

use super::{NpcInfo, PlayerInfo, Roster};

impl Roster {
    /// Training dummy NPCs seen in the encounter
    pub fn training_dummies(&self) -> impl Iterator<Item = &NpcInfo> {
        self.npcs
            .values()
            .filter(|npc| lookup_boss(npc.class_id).is_some_and(|b| b.content_type == ContentType::TrainingDummy))
    }

    /// Set the log_ids of NPCs that were dead at the end of the prior encounter.
    /// These NPCs will be excluded from registration in this encounter.
    pub fn set_prior_dead_npcs(&mut self, ids: HashSet<i64>) {
        self.prior_dead_npc_log_ids = ids;
    }

    /// Get HP percentage for a specific NPC ID
    pub fn get_npc_hp_pct(&self, npc_id: i64) -> Option<f32> {
        self.npcs.get(&npc_id).map(|n| n.hp_percent())
    }

    /// Check if an NPC already has a recorded HP value (max_hp > 0).
    /// Used to decide whether to accept source-entity HP snapshots:
    /// only accept them for first-sighting fallback when no prior HP exists.
    pub fn npc_has_hp(&self, log_id: i64) -> bool {
        self.npcs.get(&log_id).is_some_and(|n| n.max_hp > 0)
    }

    /// Cheap refcount clone of the cached boss entity IDs.
    /// Used for `EntityFilter::Boss` / `NpcExceptBoss` matching in source/target
    /// filters. The cache is refreshed once per event via [`Self::refresh_eval_caches`].
    pub fn boss_entity_ids(&self) -> Arc<std::collections::HashSet<i64>> {
        Arc::clone(&self.boss_ids_cache)
    }

    /// The cached boss entity IDs, borrowed
    pub fn boss_ids(&self) -> &std::collections::HashSet<i64> {
        &self.boss_ids_cache
    }

    /// Rebuild the boss ID cache when the NPC roster has grown
    pub(in crate::encounter) fn refresh_boss_ids(&mut self) {
        if self.boss_ids_cache_len != self.npcs.len() {
            self.boss_ids_cache = Arc::new(self.npcs.values().filter(|n| n.is_boss).map(|n| n.log_id).collect());
            self.boss_ids_cache_len = self.npcs.len();
        }
    }

    /// Update last-known positions for the event's entities.
    /// Called once per event, before any trigger evaluation.
    pub fn update_entity_positions(&mut self, event: &CombatEvent) {
        let src = event.source_entity.position.filter(|_| event.source_entity.log_id != 0);
        let tgt = event.target_entity.position.filter(|_| event.target_entity.log_id != 0);
        if src.is_none() && tgt.is_none() {
            return;
        }
        let map = Arc::make_mut(&mut self.entity_positions);
        if let Some(pos) = src {
            map.insert(event.source_entity.log_id, pos);
        }
        if let Some(pos) = tgt {
            map.insert(event.target_entity.log_id, pos);
        }
    }

    /// Last-known world position of an entity, if any event has carried one.
    pub fn entity_position(&self, entity_id: i64) -> Option<Position> {
        self.entity_positions.get(&entity_id).copied()
    }

    /// Cheap refcount clone of the last-known position map (for FilterContext).
    pub fn entity_positions(&self) -> Arc<HashMap<i64, Position>> {
        Arc::clone(&self.entity_positions)
    }

    pub fn get_entity_name(&self, id: i64) -> Option<IStr> {
        self.players
            .get(&id)
            .map(|e| e.name)
            .or_else(|| self.npcs.get(&id).map(|e| e.name))
    }

    pub fn get_entity_type(&self, id: i64) -> Option<EntityType> {
        if self.players.contains_key(&id) {
            Some(EntityType::Player)
        } else {
            self.npcs.get(&id).map(|e| e.entity_type)
        }
    }

    /// Get the local player's current target entity ID.
    /// Returns `None` if the player isn't tracked or has no target.
    pub fn local_player_target_id(&self, local_player_id: i64) -> Option<i64> {
        self.players
            .get(&local_player_id)
            .map(|p| p.current_target_id)
            .filter(|&id| id != 0)
    }

    /// Set an entity's current target (works for both players and NPCs)
    pub fn set_entity_target(&mut self, entity_id: i64, target_id: i64) {
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.current_target_id = target_id;
        } else if let Some(npc) = self.npcs.get_mut(&entity_id) {
            npc.current_target_id = target_id;
        } else {
            // Buffer target for NPCs not yet registered (TargetSet arrived before InCombat)
            self.pending_npc_targets.insert(entity_id, target_id);
        }
    }

    /// Clear an entity's current target (works for both players and NPCs)
    pub fn clear_entity_target(&mut self, entity_id: i64) {
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.current_target_id = 0;
        } else if let Some(npc) = self.npcs.get_mut(&entity_id) {
            npc.current_target_id = 0;
        }
    }

    /// Get an entity's current target (works for both players and NPCs)
    pub fn get_current_target(&self, entity_id: i64) -> Option<i64> {
        if let Some(player) = self.players.get(&entity_id) {
            if player.current_target_id != 0 {
                return Some(player.current_target_id);
            }
        } else if let Some(npc) = self.npcs.get(&entity_id)
            && npc.current_target_id != 0
        {
            return Some(npc.current_target_id);
        }
        None
    }
}

/// Update HP for a specific entity
/// Returns `Some((old_hp, new_hp))` if HP changed significantly
pub fn update_entity_hp(enc: &mut CombatEncounter, npc_id: i64, current: i32, max: i32) -> Option<(f32, f32)> {
    let combat_secs = enc.lifecycle.combat_time_secs;
    let in_combat = matches!(enc.lifecycle.state, EncounterState::InCombat);
    let npc = enc.roster.npcs.get_mut(&npc_id)?;

    // Use current HP as "old" for first readings - prevents false threshold crossings
    let old_percent = npc.hp_percent();

    // Track by all identifiers
    npc.current_hp = current;
    npc.max_hp = max;
    if current < max {
        npc.is_displayed = true;
    }

    let new_pct = npc.hp_percent();
    // Lowest HP belongs to the pull: lines before it or after its exit don't count
    if in_combat && new_pct < npc.lowest_hp_pct {
        npc.lowest_hp_pct = new_pct;
        npc.lowest_hp_at_secs = combat_secs;
    }
    if old_percent != new_pct {
        Some((old_percent, new_pct))
    } else {
        None
    }
}

pub fn track_event_entities(enc: &mut CombatEncounter, event: &CombatEvent) {
    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        return;
    }

    // For TARGETSET/TARGETCLEARED, track the source entity (player, NPC, or companion)
    // so we can set their current target before the entity lookup
    if event.effect.effect_id == effect_id::TARGETSET || event.effect.effect_id == effect_id::TARGETCLEARED {
        try_track_entity(enc, &event.source_entity, event.timestamp);
        return;
    }

    try_track_entity(enc, &event.source_entity, event.timestamp);
    try_track_entity(enc, &event.target_entity, event.timestamp);
}

#[inline]
fn try_track_entity(enc: &mut CombatEncounter, entity: &Entity, timestamp: NaiveDateTime) {
    // Dont register zero health entities. A known player at 0 HP is still
    // an observation (the killing blow): record it so their last-seen HP
    // reads dead until they are next seen alive.
    if entity.health.0.is_zero() {
        if entity.entity_type == EntityType::Player
            && let Some(p) = enc.roster.players.get_mut(&entity.log_id)
        {
            p.last_seen_at = Some(timestamp);
            p.current_hp = 0;
        }
        return;
    }

    match entity.entity_type {
        EntityType::Player => {
            enc.roster
                .players
                .entry(entity.log_id)
                .and_modify(|p| {
                    p.last_seen_at = Some(timestamp);
                    p.current_hp = entity.health.0;
                    p.max_hp = entity.health.1;
                })
                .or_insert_with(|| PlayerInfo {
                    id: entity.log_id,
                    name: entity.name,
                    first_seen_at: Some(timestamp),
                    last_seen_at: Some(timestamp),
                    current_hp: entity.health.0,
                    max_hp: entity.health.1,
                    ..Default::default()
                });
        }
        EntityType::Npc | EntityType::Companion => {
            // Only register NPCs/companions during active combat to avoid stale entries
            // from targeting nearby enemies during grace period (e.g., boss jumping down
            // after trash) or mount/dismount respawns between encounters
            if enc.lifecycle.state != EncounterState::InCombat {
                return;
            }

            // Skip NPCs that were dead at the end of the prior encounter.
            // Prevents stale dead NPCs from bleeding into a new encounter when
            // encounters transition quickly (e.g., wipe and immediate repull).
            if enc.roster.prior_dead_npc_log_ids.contains(&entity.log_id) {
                tracing::trace!(
                    "[ENCOUNTER] Skipping NPC registration for log_id={} (dead in prior encounter)",
                    entity.log_id
                );
                return;
            }

            let pending_target = enc.roster.pending_npc_targets.remove(&entity.log_id).unwrap_or(0);
            enc.roster.npcs.entry(entity.log_id).or_insert_with(|| NpcInfo {
                name: entity.name,
                entity_type: entity.entity_type,
                log_id: entity.log_id,
                class_id: entity.class_id,
                first_seen_at: Some(timestamp),
                current_hp: entity.health.0,
                max_hp: entity.health.1,
                is_boss: is_boss(entity.class_id),
                current_target_id: pending_target,
                ..Default::default()
            });
        }
        _ => {}
    }
}
