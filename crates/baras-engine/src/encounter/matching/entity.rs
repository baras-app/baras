use super::trigger_eval::FilterContext;
use crate::dsl::{EntityDefinition, EntityFilter, EntitySelectorExt};
use crate::encounter::PvpFaction;
use crate::log::EntityType;
use crate::signal::Party;

pub(crate) trait EntityFilterMatching {
    fn matches(&self, ctx: &FilterContext, party: Party) -> bool;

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
    fn matches(&self, ctx: &FilterContext, party: Party) -> bool {
        let is_local = ctx.local_player_id == Some(party.id);
        let is_player = party.entity_type == EntityType::Player;
        let is_companion = party.entity_type == EntityType::Companion;
        let is_npc = party.entity_type == EntityType::Npc;
        // None in PvE or if not yet classified; the local player is always friendly.
        let faction = ctx.pvp_factions.as_ref().and_then(|factions| {
            if is_local {
                Some(PvpFaction::Friendly)
            } else {
                factions.get(&party.id).copied()
            }
        });

        match self {
            EntityFilter::LocalPlayer => is_local && is_player,
            EntityFilter::OtherPlayers => !is_local && is_player,
            EntityFilter::AnyPlayer => is_player,
            // PvP faction filters: in PvE every player is friendly, none are enemies
            EntityFilter::AnyFriendlyPlayer => {
                is_player && (ctx.pvp_factions.is_none() || faction == Some(PvpFaction::Friendly))
            }
            EntityFilter::AnyEnemyPlayer => is_player && faction == Some(PvpFaction::Enemy),

            EntityFilter::AnyCompanion => is_companion,
            EntityFilter::AnyPlayerOrCompanion => is_player || is_companion,

            EntityFilter::AnyExceptLocal => !is_local,
            EntityFilter::CurrentTarget => ctx.current_target_id == Some(party.id),

            EntityFilter::AnyNpc => is_npc,
            EntityFilter::Boss => is_npc && ctx.boss_entity_ids.contains(&party.id),
            EntityFilter::NpcExceptBoss => is_npc && !ctx.boss_entity_ids.contains(&party.id),

            EntityFilter::Selector(selectors) => {
                selectors.matches_with_roster(ctx.entities, party.npc_id, Some(party.name()))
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
