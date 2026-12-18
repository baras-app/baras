use crate::combat_log::{CombatEvent, EntityType};
use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::effect_type_id;
use crate::state::SessionCache;

use super::PvpFaction;

/// Scoreboard kills/deaths for the local player. Counted on the real Death line
/// (one per death in PvP logs), not behind `already_dead`: the 0-HP synthetic
/// death usually marks the target dead on the killing hit, before this line.
pub fn record_pvp_death(enc: &mut CombatEncounter, event: &CombatEvent, local_id: i64) {
    if !enc.is_pvp()
        || enc.lifecycle.state != EncounterState::InCombat
        || event.target_entity.entity_type != EntityType::Player
    {
        return;
    }
    let target_id = event.target_entity.log_id;
    if target_id == local_id {
        enc.pvp.score.record_local_death();
    } else if enc.pvp.factions.faction_of(target_id, local_id) == Some(PvpFaction::Enemy) {
        enc.pvp
            .score
            .record_enemy_death(target_id, event.source_entity.log_id, local_id, event.timestamp);
    }
}

/// Medal count is a running value the game reports, not a sum, so it's read in
/// every encounter state (awards can land right at round/match end). Runs
/// before `handle_area_transition` so `current_area` is still the old area.
pub fn track_pvp_medals(event: &CombatEvent, cache: &mut SessionCache) {
    if event.effect.type_id == effect_type_id::AREAENTERED {
        // A new match; re-entering the same area (Voidstar round swap) continues it
        if crate::game_data::is_pvp_area(event.effect.effect_id) && event.effect.effect_id != cache.current_area.area_id
        {
            cache.pvp_medals = 0;
        }
    } else if event.effect.effect_id == crate::game_data::MEDALS_EFFECT_ID
        && event.target_entity.log_id == cache.player.id
        && (event.effect.type_id == effect_type_id::APPLYEFFECT
            || event.effect.type_id == effect_type_id::MODIFYCHARGES)
    {
        let medals = event.details.charges.max(0) as u32;
        cache.pvp_medals = medals;
        // Also on the fight itself, so it survives an area change before it ends
        if let Some(enc) = cache.current_encounter_mut()
            && enc.is_pvp()
            && enc.lifecycle.state == EncounterState::InCombat
        {
            enc.pvp.score.medals = medals;
        }
    }
}
