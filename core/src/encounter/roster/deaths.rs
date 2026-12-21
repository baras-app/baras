use chrono::NaiveDateTime;

use crate::combat_log::EntityType;
use crate::encounter::{CombatEncounter, EncounterState};

use super::Roster;

impl Roster {
    pub fn set_entity_alive(&mut self, entity_id: i64, entity_type: &EntityType) {
        match entity_type {
            EntityType::Player => {
                if let Some(player) = self.players.get_mut(&entity_id) {
                    // Only allow revival if player hasn't used medcenter/probe revive
                    if !player.received_revive_immunity {
                        player.is_dead = false;
                        player.death_time = None;
                    }
                }
            }
            EntityType::Npc | EntityType::Companion => {
                if let Some(npc) = self.npcs.get_mut(&entity_id) {
                    npc.is_dead = false;
                    npc.death_time = None;
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn set_entity_death(
    enc: &mut CombatEncounter,
    entity_id: i64,
    entity_type: &EntityType,
    timestamp: NaiveDateTime,
    killer_id: i64,
) {
    match entity_type {
        EntityType::Player => {
            let secs = enc.lifecycle.combat_secs_at(timestamp);
            // Only deaths inside combat belong to the pull: a reset jump to
            // the checkpoint while this encounter waits for the next pull,
            // or a death after combat exited, is downtime
            let in_combat = match enc.lifecycle.state {
                EncounterState::InCombat => true,
                EncounterState::PostCombat { exit_time } => timestamp <= exit_time,
                EncounterState::NotStarted => false,
            };
            if let Some(player) = enc.roster.players.get_mut(&entity_id) {
                // A synthetic death (0 HP observed) precedes the real Death
                // event by a fraction of a second; keep one record per death
                // and let the authoritative timestamp and killer win.
                if player.is_dead {
                    if let Some(last) = enc.roster.deaths.iter_mut().rev().find(|(id, ..)| *id == entity_id) {
                        last.1 = secs;
                        if killer_id != 0 {
                            last.2 = killer_id;
                        }
                    }
                } else if in_combat {
                    enc.roster.deaths.push((entity_id, secs, killer_id));
                }
                player.is_dead = true;
                player.death_time = Some(timestamp);
            }
        }
        EntityType::Npc | EntityType::Companion => {
            if let Some(npc) = enc.roster.npcs.get_mut(&entity_id) {
                npc.is_dead = true;
                npc.death_time = Some(timestamp);
            }
        }
        _ => {}
    }
}

/// Latch `all_players_dead` once every player seen in this pull is dead.
/// Returns true only on the event that sets it.
pub fn check_all_players_dead(enc: &mut CombatEncounter) -> bool {
    if enc.roster.all_players_dead {
        return false;
    }
    // Only check during active combat - deaths during NotStarted are pre-combat
    // and shouldn't affect the upcoming encounter
    if enc.lifecycle.state != EncounterState::InCombat {
        return false;
    }
    // Only consider players seen during actual combat (after enter_combat_time)
    // This filters out players who were tracked pre-combat but left/switched characters
    let dominated_players: Vec<_> = enc
        .roster
        .players
        .values()
        .filter(|p| {
            enc.lifecycle
                .enter_combat_time
                .is_none_or(|combat_start| p.last_seen_at.is_some_and(|seen| seen >= combat_start))
        })
        .collect();

    enc.roster.all_players_dead = !dominated_players.is_empty() && dominated_players.iter().all(|p| p.is_dead);
    enc.roster.all_players_dead
}
