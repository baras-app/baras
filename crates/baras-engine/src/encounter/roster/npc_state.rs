use hashbrown::HashMap;

use crate::dsl::HpMarker;
use crate::encounter::{CombatEncounter, mechanics};
use crate::game_data::Discipline;
use crate::game_time::GameTime;
use crate::intern::resolve;
use crate::log::EntityType;
use baras_types::Position;

use super::{ActiveShield, NpcInfo, PlayerInfo};

/// Who somebody has targeted
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target<'a> {
    pub id: i64,
    /// None for somebody the fight has not shown yet
    pub name: Option<&'a str>,
    pub is_player: bool,
    pub discipline: Option<Discipline>,
}

/// One NPC of a fight, as the log last showed it
#[derive(Debug, Clone)]
pub struct NpcState<'a> {
    pub entity_id: i64,
    /// The same for all of its kind
    pub npc_id: i64,
    pub name: &'a str,
    /// Of a player
    pub is_companion: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub is_dead: bool,
    pub died_at: Option<GameTime>,
    /// 0-100
    pub lowest_hp_pct: f32,
    /// Seconds into the fight
    pub lowest_hp_at_secs: f32,
    pub target: Option<Target<'a>>,
    pub position: Option<Position>,
    pub first_seen_at: Option<GameTime>,
    /// Alive
    pub last_seen_at: Option<GameTime>,

    // ─── From the definitions ───────────────────────────────────────────────
    pub is_boss: bool,
    pub is_kill_target: bool,
    pub show_on_hp_overlay: bool,
    /// HP% at which it leaves the fight without dying
    pub pushes_at: Option<f32>,
    /// Those that apply now
    pub hp_markers: Vec<&'a HpMarker>,
    pub shields: Vec<ActiveShield>,

    /// Whether `boss_health` has it: `show_on_hp_overlay`, hurt or shielded once, and not pushed out for good
    pub in_boss_health: bool,
}

/// In the order they showed up
pub(crate) fn npc_states<'a>(enc: &'a CombatEncounter, registry: &'a HashMap<i64, PlayerInfo>) -> Vec<NpcState<'a>> {
    states_where(enc, registry, |_| true)
}

pub(super) fn boss_states<'a>(enc: &'a CombatEncounter, registry: &'a HashMap<i64, PlayerInfo>) -> Vec<NpcState<'a>> {
    states_where(enc, registry, |npc| in_boss_health(enc, npc))
}

fn states_where<'a>(
    enc: &'a CombatEncounter,
    registry: &'a HashMap<i64, PlayerInfo>,
    wanted: impl Fn(&NpcInfo) -> bool,
) -> Vec<NpcState<'a>> {
    let mut npcs: Vec<_> = enc.roster.npcs.values().filter(|npc| wanted(npc)).collect();
    npcs.sort_unstable_by_key(|npc| (npc.first_seen_at, npc.log_id));
    npcs.into_iter().map(|npc| state(enc, registry, npc)).collect()
}

/// The registry is the source of truth for disciplines
pub(super) fn target<'a>(
    enc: &'a CombatEncounter,
    registry: &'a HashMap<i64, PlayerInfo>,
    id: i64,
) -> Option<Target<'a>> {
    let player = enc.roster.players.get(&id);
    (id != 0).then(|| Target {
        id,
        name: enc.roster.get_entity_name(id).map(resolve),
        is_player: player.is_some(),
        discipline: registry
            .get(&id)
            .or(player)
            .and_then(|p| Discipline::from_guid(p.discipline_id)),
    })
}

fn state<'a>(enc: &'a CombatEncounter, registry: &'a HashMap<i64, PlayerInfo>, npc: &'a NpcInfo) -> NpcState<'a> {
    let entity = enc
        .active_boss_definition()
        .and_then(|boss| boss.def.entity_for_id(npc.class_id));
    NpcState {
        entity_id: npc.log_id,
        npc_id: npc.class_id,
        name: resolve(npc.name),
        is_companion: npc.entity_type == EntityType::Companion,
        hp: npc.current_hp,
        max_hp: npc.max_hp,
        is_dead: npc.is_dead,
        died_at: npc.death_time.map(GameTime::from_log),
        lowest_hp_pct: npc.lowest_hp_pct,
        lowest_hp_at_secs: npc.lowest_hp_at_secs,
        target: target(enc, registry, npc.current_target_id),
        position: enc.roster.entity_position(npc.log_id),
        first_seen_at: npc.first_seen_at.map(GameTime::from_log),
        last_seen_at: npc.last_seen_at.map(GameTime::from_log),
        is_boss: npc.is_boss,
        is_kill_target: entity.is_some_and(|e| e.is_kill_target()),
        show_on_hp_overlay: shows_on_hp_overlay(enc, npc),
        pushes_at: entity.and_then(|e| e.pushes_at),
        hp_markers: entity
            .into_iter()
            .flat_map(|e| &e.hp_markers)
            .filter(|marker| applies(enc, marker))
            .collect(),
        shields: entity
            .into_iter()
            .flat_map(|e| e.shields.iter().enumerate().map(move |(idx, shield)| (e, idx, shield)))
            .filter_map(|(e, idx, shield)| {
                let key = (npc.log_id, e.name.clone(), idx);
                let &(remaining, total) = enc.mechanics.boss_shields.get(&key)?;
                Some(ActiveShield {
                    label: shield.label.clone(),
                    remaining,
                    total,
                    icon_ability_id: shield.icon_id(),
                })
            })
            .collect(),
        in_boss_health: in_boss_health(enc, npc),
    }
}

/// An id two entities share is shown if either one is
fn shows_on_hp_overlay(enc: &CombatEncounter, npc: &NpcInfo) -> bool {
    enc.active_boss_definition().is_some_and(|boss| {
        let mut entities = boss.def.entities.iter();
        entities.any(|e| e.shows_on_hp_overlay() && e.ids.contains(&npc.class_id))
    })
}

/// Qualifying is sticky, so one healed back to 100% stays visible
fn in_boss_health(enc: &CombatEncounter, npc: &NpcInfo) -> bool {
    let stays_pushed = || {
        enc.active_boss_definition()
            .and_then(|boss| boss.def.entity_for_id(npc.class_id))
            .is_some_and(|e| e.stays_pushed(npc.lowest_hp_pct))
    };
    npc.is_displayed && shows_on_hp_overlay(enc, npc) && !stays_pushed()
}

/// To this difficulty, group size and state of the fight
fn applies(enc: &CombatEncounter, marker: &HpMarker) -> bool {
    let difficulty = enc.ident.difficulty;
    (marker.difficulties.is_empty()
        || difficulty.is_none_or(|d| marker.difficulties.iter().any(|key| d.matches_config_key(key))))
        && marker
            .group_size
            .is_none_or(|size| difficulty.is_none_or(|d| d.group_size() == size))
        && mechanics::evaluate_conditions(enc, &marker.conditions)
}
