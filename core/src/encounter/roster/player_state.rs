use baras_types::PvpFaction;
use hashbrown::HashMap;

use crate::combat_log::Position;
use crate::context::{GameTime, resolve};
use crate::encounter::CombatEncounter;
use crate::game_data::Discipline;

use super::npc_state::target;
use super::{PlayerGear, PlayerInfo, Target};

/// One player of a fight, as the log last showed them
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerState<'a> {
    pub id: i64,
    pub name: &'a str,
    pub discipline: Option<Discipline>,
    pub hp: i32,
    pub max_hp: i32,
    /// In PvP by their HP alone: a respawn is not logged
    pub is_dead: bool,
    pub died_at: Option<GameTime>,
    /// By a medcenter or probe
    pub revived_out_of_combat: bool,
    /// In PvP the player they hit last, when the log does not show their target
    pub target: Option<Target<'a>>,
    pub position: Option<Position>,
    pub first_seen_at: Option<GameTime>,
    pub last_seen_at: Option<GameTime>,
    /// Some only in PvP, once the log has shown it
    pub faction: Option<PvpFaction>,
    /// As logged at the start of the fight
    pub gear: PlayerGear,
}

/// In the order they showed up
pub(crate) fn player_states<'a>(
    enc: &'a CombatEncounter,
    registry: &'a HashMap<i64, PlayerInfo>,
    local_player_id: i64,
) -> Vec<PlayerState<'a>> {
    let is_pvp = enc.is_pvp();
    let mut players: Vec<_> = enc
        .roster
        .players
        .values()
        .map(|p| {
            let known = registry.get(&p.id);
            let target_id = match p.current_target_id {
                0 if is_pvp => p.last_offensive_target_id,
                id => id,
            };
            PlayerState {
                id: p.id,
                name: resolve(p.name),
                discipline: known.or(Some(p)).and_then(|p| Discipline::from_guid(p.discipline_id)),
                hp: p.current_hp,
                max_hp: p.max_hp,
                is_dead: if is_pvp {
                    p.current_hp == 0 && p.max_hp > 0
                } else {
                    p.is_dead
                },
                died_at: p.death_time.map(GameTime::from_log),
                revived_out_of_combat: p.received_revive_immunity,
                target: target(enc, registry, target_id),
                position: enc.roster.entity_position(p.id),
                first_seen_at: p.first_seen_at.map(GameTime::from_log),
                last_seen_at: p.last_seen_at.map(GameTime::from_log),
                faction: is_pvp
                    .then(|| enc.pvp.factions.faction_of(p.id, local_player_id))
                    .flatten(),
                gear: enc
                    .roster
                    .gear
                    .get(&p.id)
                    .copied()
                    .or(known.map(|p| p.gear))
                    .unwrap_or_default(),
            }
        })
        .collect();
    players.sort_unstable_by_key(|p| (p.first_seen_at, p.id));
    players
}
