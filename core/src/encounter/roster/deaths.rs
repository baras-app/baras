use baras_types::history::PullDeath;
use chrono::NaiveDateTime;

use crate::combat_log::EntityType;
use crate::context::resolve;
use crate::encounter::{CombatEncounter, EncounterState};

use super::Roster;

/// The Death line follows the 0 HP already taken as the death by up to 3 s
const DEATH_LINE_DELAY_SECS: i64 = 3;

impl Roster {
    pub fn set_entity_alive(&mut self, entity_id: i64, entity_type: &EntityType) {
        match entity_type {
            EntityType::Player => {
                if let Some(player) = self.players.get_mut(&entity_id) {
                    // No revival after a medcenter/probe revive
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
            // Only deaths inside combat belong to the pull: a reset jump to the checkpoint while this encounter
            // waits, or a death after combat exited, is downtime
            let in_combat = match enc.lifecycle.state {
                EncounterState::InCombat => true,
                EncounterState::PostCombat { exit_time } => timestamp <= exit_time,
                EncounterState::NotStarted => false,
            };
            if let Some(player) = enc.roster.players.get_mut(&entity_id) {
                // A synthetic death (0 HP observed) precedes the real Death event; keep one record and let the
                // authoritative timestamp and killer win. Later than that it is a new death: a player back from the
                // medcenter stays marked dead.
                let same_death = player.is_dead
                    && player
                        .death_time
                        .is_none_or(|t| (timestamp - t).num_seconds() <= DEATH_LINE_DELAY_SECS);
                if same_death {
                    // Not an earlier death of the same player: this one may have been left out as downtime
                    let recorded = player.death_time.map(|t| enc.lifecycle.combat_secs_at(t));
                    if let Some(last) = enc
                        .roster
                        .deaths
                        .iter_mut()
                        .rev()
                        .find(|(id, at, _)| *id == entity_id && Some(*at) == recorded)
                    {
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

/// For a pull that ended before the line that showed it was over. A Death line late for the last hits stays.
pub(crate) fn drop_deaths_after(enc: &mut CombatEncounter, end: NaiveDateTime) {
    let last = enc.lifecycle.combat_secs_at(end) + DEATH_LINE_DELAY_SECS as f32;
    enc.roster.deaths.retain(|(_, secs, _)| *secs <= last);
}

/// Without those after the kill, when the game can keep the raid in combat for over a minute. Only final once the
/// encounter has ended: a later victory trigger moves the kill time.
pub(super) fn pull_deaths(enc: &CombatEncounter) -> impl Iterator<Item = &(i64, f32, i64)> {
    let kill = enc
        .lifecycle
        .victory_triggered_at
        .map(|t| enc.lifecycle.combat_secs_at(t));
    enc.roster
        .deaths
        .iter()
        .filter(move |(_, secs, _)| kill.is_none_or(|kill| *secs <= kill))
}

pub(crate) fn death_list(enc: &CombatEncounter) -> Vec<PullDeath> {
    pull_deaths(enc)
        .map(|&(entity_id, secs, killer)| PullDeath {
            entity_id,
            name: enc
                .roster
                .players
                .get(&entity_id)
                .map(|p| resolve(p.name).to_string())
                .unwrap_or_default(),
            secs,
            killer,
        })
        .collect()
}

/// Returns true only on the event that sets it.
pub fn check_all_players_dead(enc: &mut CombatEncounter) -> bool {
    if enc.roster.all_players_dead {
        return false;
    }
    // Deaths during NotStarted are pre-combat and must not affect the upcoming encounter
    if enc.lifecycle.state != EncounterState::InCombat {
        return false;
    }
    // Only players seen during combat (filters out ones tracked pre-combat who left/switched characters)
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
