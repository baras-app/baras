use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::PvpAreaKind;

use super::{PvpFaction, PvpOutcome};

/// Decide an arena round from faction deaths: a fully dead team ends the
/// round (there are no battle rezzes in PvP), so the result is final the
/// moment it's observed — the round-end Revived burst can't undo it.
/// Called on player deaths.
pub fn check_arena_round_outcome(enc: &mut CombatEncounter, local_player_id: i64) {
    if enc.pvp.arena_outcome.is_some()
        || enc.lifecycle.state != EncounterState::InCombat
        || enc.pvp_kind() != Some(PvpAreaKind::Arena)
    {
        return;
    }

    let (mut friendly_total, mut friendly_dead) = (0u32, 0u32);
    let (mut enemy_total, mut enemy_dead) = (0u32, 0u32);
    for (id, player) in &enc.roster.players {
        // Only players seen during this round's combat
        let in_combat = enc
            .lifecycle
            .enter_combat_time
            .is_none_or(|start| player.last_seen_at.is_some_and(|seen| seen >= start));
        if !in_combat {
            continue;
        }
        let (total, dead) = match enc.pvp.factions.faction_of(*id, local_player_id) {
            Some(PvpFaction::Friendly) => (&mut friendly_total, &mut friendly_dead),
            Some(PvpFaction::Enemy) => (&mut enemy_total, &mut enemy_dead),
            None => continue,
        };
        *total += 1;
        if player.is_dead {
            *dead += 1;
        }
    }

    if friendly_total > 0 && friendly_dead == friendly_total {
        enc.pvp.arena_outcome = Some(PvpOutcome::Loss);
    } else if enemy_total > 0 && enemy_dead == enemy_total {
        enc.pvp.arena_outcome = Some(PvpOutcome::Win);
    }
}
