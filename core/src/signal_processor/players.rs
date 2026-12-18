//! Session-level player handling: local player identity, disciplines, gear and health

use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::encounter::PlayerGear;
use crate::game_data::{Discipline, effect_id, effect_type_id, narrow_disciplines, resolved_discipline};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

pub fn observe_local_player_identity(event: &CombatEvent, cache: &mut SessionCache) {
    let identifies_local_player =
        event.effect.type_id == effect_type_id::AREAENTERED || event.effect.effect_id == effect_id::ENTERCOMBAT;
    if !cache.player_initialized
        && identifies_local_player
        && event.source_entity.entity_type == EntityType::Player
        && event.source_entity.log_id != 0
    {
        cache.player.name = event.source_entity.name;
        cache.player.id = event.source_entity.log_id;
    }
}

/// Handle DisciplineChanged events for player initialization and role detection.
pub fn handle_discipline_event(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    if event.effect.type_id != effect_type_id::DISCIPLINECHANGED {
        return;
    }

    // A discipline batch is sorted by entity ID, not by raid position and
    // not with the local player first. Only update the identity established
    // by AreaEntered or EnterCombat.
    if event.source_entity.log_id == cache.player.id {
        update_primary_player(event, cache);
        if cache.player_initialized {
            out.push(GameSignal::PlayerInitialized {
                entity_id: cache.player.id,
                name: cache.player.name,
                timestamp: event.timestamp,
            });
        }
    }

    // Register player discipline in session-level registry
    register_player_discipline(event, cache);

    // Emit DisciplineChanged for ALL players (used for raid frame role detection)
    if event.effect.discipline_id != 0 {
        out.push(GameSignal::DisciplineChanged {
            entity_id: event.source_entity.log_id,
            class_id: event.effect.effect_id,
            discipline_id: event.effect.discipline_id,
            timestamp: event.timestamp,
        });
    }
}

pub fn update_primary_player(event: &CombatEvent, cache: &mut SessionCache) {
    if !cache.player_initialized {
        cache.player.name = event.source_entity.name;
        cache.player.id = event.source_entity.log_id;
        cache.player_initialized = true;
    }
    cache.player.class_name = resolve(event.effect.effect_name).to_string();
    cache.player.class_id = event.effect.effect_id;
    cache.player.discipline_id = event.effect.discipline_id;
    cache.player.discipline_name = resolve(event.effect.discipline_name).to_string();
}

pub fn register_player_discipline(event: &CombatEvent, cache: &mut SessionCache) {
    // Only register actual players, not companions
    if event.source_entity.entity_type != EntityType::Player {
        return;
    }

    let player = cache.player_disciplines.entry(event.source_entity.log_id).or_default();
    player.id = event.source_entity.log_id;
    player.name = event.source_entity.name;
    player.class_id = event.effect.effect_id;
    player.class_name = resolve(event.effect.effect_name).to_string();
    player.discipline_id = event.effect.discipline_id;
    player.discipline_name = resolve(event.effect.discipline_name).to_string();
    player.discipline_inferred = false;
    player.is_dead = false;
    player.death_time = None;
    player.received_revive_immunity = false;
    player.current_target_id = 0;
    player.last_seen_at = Some(event.timestamp);
    if event.source_entity.health.1 > 0 {
        player.current_hp = event.source_entity.health.0;
        player.max_hp = event.source_entity.health.1;
    }
}

/// 8.0 logs item rating (on DisciplineChanged) and durability for each group member at every pull
/// start; the session registry keeps the latest, the current encounter its own copy.
pub fn record_player_gear(event: &CombatEvent, cache: &mut SessionCache) {
    let amount = event.details.resource_amount;
    let is_rating = event.effect.type_id == effect_type_id::DISCIPLINECHANGED;
    if !(is_rating || event.effect.type_id == effect_type_id::AVERAGE_DURABILITY)
        || amount <= 0.0
        || event.source_entity.entity_type != EntityType::Player
    {
        return;
    }
    let id = event.source_entity.log_id;
    let set = |gear: &mut PlayerGear| {
        if is_rating {
            gear.item_rating = Some(amount as u16);
        } else {
            gear.durability = Some(amount);
        }
    };
    // DisciplineChanged registered the player just before; never create a registry entry here
    if let Some(player) = cache.player_disciplines.get_mut(&id) {
        set(&mut player.gear);
    }
    if let Some(enc) = cache.current_encounter_mut() {
        set(enc.roster.gear.entry(id).or_default());
    }
}

/// Infer discipline from the abilities used by players whose discipline
/// is unknown, narrowing the candidates until one is left. Enemy players in PvP never emit DisciplineChanged events,
/// so this is the only way they get a discipline (and thus a role).
/// Matches ability activations and damage/heal events, where the log's
/// source entity is the ability's caster. Effect apply/remove lines are
/// excluded: RemoveEffect is logged with the *affected* entity as source
/// while naming the caster's ability, which would misattribute HoT/DoT
/// recipients.
pub fn detect_discipline_from_ability(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    let is_activation = event.effect.effect_id == effect_id::ABILITYACTIVATE;
    let is_damage_or_heal = event.effect.type_id == effect_type_id::APPLYEFFECT
        && matches!(event.effect.effect_id, effect_id::DAMAGE | effect_id::HEAL);
    if !(is_activation || is_damage_or_heal)
        || event.source_entity.entity_type != EntityType::Player
        || event.source_entity.log_id == 0
    {
        return;
    }
    if cache
        .player_disciplines
        .get(&event.source_entity.log_id)
        .is_some_and(|p| p.discipline_id != 0)
    {
        return;
    }
    let candidates = cache
        .player_disciplines
        .get(&event.source_entity.log_id)
        .map_or(0, |p| p.discipline_candidates);
    let narrowed = narrow_disciplines(candidates, event.action.action_id, is_activation);
    if narrowed == candidates {
        return;
    }

    let player = cache.player_disciplines.entry(event.source_entity.log_id).or_default();
    player.id = event.source_entity.log_id;
    player.name = event.source_entity.name;
    player.discipline_candidates = narrowed;
    let Some(discipline_id) = resolved_discipline(narrowed) else {
        return;
    };
    player.discipline_id = discipline_id;
    player.discipline_name = Discipline::from_guid(discipline_id)
        .map(|d| d.name().to_string())
        .unwrap_or_default();
    player.discipline_inferred = true;
    player.last_seen_at = Some(event.timestamp);
    if event.source_entity.health.1 > 0 {
        player.current_hp = event.source_entity.health.0;
        player.max_hp = event.source_entity.health.1;
    }

    out.push(GameSignal::DisciplineChanged {
        entity_id: event.source_entity.log_id,
        class_id: player.class_id,
        discipline_id,
        timestamp: event.timestamp,
    });
}

/// Keep roster health and freshness current without changing roster
/// membership: only events carrying a real health payload count.
pub fn update_registered_player_health(event: &CombatEvent, cache: &mut SessionCache) {
    for entity in [&event.source_entity, &event.target_entity] {
        if entity.entity_type != EntityType::Player || entity.health.1 <= 0 {
            continue;
        }
        if let Some(player) = cache.player_disciplines.get_mut(&entity.log_id) {
            player.current_hp = entity.health.0;
            player.max_hp = entity.health.1;
            player.last_seen_at = Some(event.timestamp);
        }
    }
}
