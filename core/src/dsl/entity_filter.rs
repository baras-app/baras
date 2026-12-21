use std::collections::HashSet;

use crate::combat_log::EntityType;
use crate::context::IStr;
use crate::dsl::EntityDefinition;
use crate::dsl::EntitySelectorExt;
use crate::encounter::{PvpFaction, PvpFactionMap};

pub use baras_types::{EntityFilter, EntitySelector};

pub(crate) trait EntityFilterMatching {
    /// `pvp_factions` is None in PvE, where friendly-player filters match any player and enemy filters never match.
    fn matches(
        &self,
        entities: &[EntityDefinition],
        entity_id: i64,
        entity_type: EntityType,
        entity_name: IStr,
        npc_id: i64,
        local_player_id: Option<i64>,
        current_target_id: Option<i64>,
        boss_entity_ids: &HashSet<i64>,
        pvp_factions: Option<&PvpFactionMap>,
    ) -> bool;

    /// Uses NPC class IDs from the boss config instead of runtime entity IDs.
    fn matches_challenge(
        &self,
        entities: &[EntityDefinition],
        is_player: bool,
        is_local_player: bool,
        is_current_target: bool,
        name: &str,
        npc_id: Option<i64>,
        boss_npc_ids: &[i64],
    ) -> bool;
}

impl EntityFilterMatching for EntityFilter {
    fn matches(
        &self,
        entities: &[EntityDefinition],
        entity_id: i64,
        entity_type: EntityType,
        entity_name: IStr,
        npc_id: i64,
        local_player_id: Option<i64>,
        current_target_id: Option<i64>,
        boss_entity_ids: &HashSet<i64>,
        pvp_factions: Option<&PvpFactionMap>,
    ) -> bool {
        let is_local = local_player_id == Some(entity_id);
        let is_player = matches!(entity_type, EntityType::Player);
        let is_companion = matches!(entity_type, EntityType::Companion);
        let is_npc = matches!(entity_type, EntityType::Npc);
        // None in PvE or if not yet classified; the local player is always friendly.
        let faction = pvp_factions.and_then(|m| {
            if is_local {
                Some(PvpFaction::Friendly)
            } else {
                m.get(&entity_id).copied()
            }
        });

        match self {
            EntityFilter::LocalPlayer => is_local && is_player,
            EntityFilter::OtherPlayers => !is_local && is_player,
            EntityFilter::AnyPlayer => is_player,
            // PvP faction filters: in PvE every player is friendly, none are enemies
            EntityFilter::AnyFriendlyPlayer => {
                is_player && (pvp_factions.is_none() || faction == Some(PvpFaction::Friendly))
            }
            EntityFilter::AnyEnemyPlayer => is_player && faction == Some(PvpFaction::Enemy),

            EntityFilter::AnyCompanion => is_companion,
            EntityFilter::AnyPlayerOrCompanion => is_player || is_companion,

            EntityFilter::AnyExceptLocal => !is_local,
            EntityFilter::CurrentTarget => current_target_id == Some(entity_id),

            EntityFilter::AnyNpc => is_npc,
            EntityFilter::Boss => is_npc && boss_entity_ids.contains(&entity_id),
            EntityFilter::NpcExceptBoss => is_npc && !boss_entity_ids.contains(&entity_id),

            EntityFilter::Selector(selectors) => {
                let resolved_name = crate::context::resolve(entity_name);
                selectors.matches_with_roster(entities, npc_id, Some(resolved_name))
            }

            EntityFilter::Any => true,
        }
    }

    fn matches_challenge(
        &self,
        entities: &[EntityDefinition],
        is_player: bool,
        is_local_player: bool,
        is_current_target: bool,
        name: &str,
        npc_id: Option<i64>,
        boss_npc_ids: &[i64],
    ) -> bool {
        let is_npc = !is_player;

        match self {
            EntityFilter::LocalPlayer => is_player && is_local_player,
            EntityFilter::OtherPlayers => is_player && !is_local_player,
            EntityFilter::AnyPlayer => is_player,
            // Challenges are PvE content: all players friendly, no enemies
            EntityFilter::AnyFriendlyPlayer => is_player,
            EntityFilter::AnyEnemyPlayer => false,

            EntityFilter::AnyCompanion | EntityFilter::AnyPlayerOrCompanion => false,

            EntityFilter::AnyExceptLocal => !is_local_player,
            EntityFilter::CurrentTarget => is_current_target,

            EntityFilter::AnyNpc => is_npc,
            EntityFilter::Boss => is_npc && npc_id.is_some_and(|id| boss_npc_ids.contains(&id)),
            EntityFilter::NpcExceptBoss => is_npc && npc_id.is_none_or(|id| !boss_npc_ids.contains(&id)),

            EntityFilter::Selector(selectors) => {
                let id = npc_id.unwrap_or(0);
                selectors.matches_with_roster(entities, id, Some(name))
            }

            EntityFilter::Any => true,
        }
    }
}
