//! Area changes and the operation timer start

use crate::combat_log::{CombatEvent, EntityType};
use crate::context::{instance_context, resolve};
use crate::encounter::EncounterState;
use crate::game_data::{Difficulty, effect_type_id};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;
use baras_types::InstanceKind;

/// Handle AreaEntered events.
pub fn handle_area_transition(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    if event.effect.type_id != effect_type_id::AREAENTERED {
        return;
    }

    // Detect character mismatch: if a different player enters an area after the
    // local character was already established, the log file contains data from
    // multiple logins (e.g., hibernation caused a second login to append here).
    if cache.player_initialized && event.source_entity.log_id != 0 && event.source_entity.log_id != cache.player.id {
        cache.character_mismatch = true;
    }

    update_area_from_event(event, cache);
    cache.pvp_match_over = false;

    // 4-player run clocks start on entry rather than at the first pull
    // (the game logs entry twice; only the second line carries the difficulty)
    if instance_context(event.effect.effect_id, event.effect.difficulty_id).0 == InstanceKind::Flashpoint {
        cache.record_timer_start(event.timestamp);
    }
    // The game logs an instance's entry twice; only the line carrying the difficulty opens a visit
    cache.enter_area(event.timestamp, event.effect.difficulty_id != 0);

    // Also update the current encounter's area/difficulty
    // BUT only if the encounter hasn't started combat yet.
    // If combat is active, the encounter should keep its original area info
    // (e.g., when player uses ReturnToMedCenter, we don't want to overwrite
    // the raid area with the medcenter/fleet area)
    let local_id = cache.player.id;
    let enc = cache.current_encounter_mut();
    if enc.lifecycle.state == EncounterState::NotStarted {
        if event.effect.difficulty_id != 0 {
            let difficulty = crate::game_data::Difficulty::from_difficulty_id(event.effect.difficulty_id);
            let difficulty_id = Some(event.effect.difficulty_id);
            let difficulty_name = Some(resolve(event.effect.difficulty_name).to_string());
            enc.ident
                .set_difficulty_info(difficulty, difficulty_id, difficulty_name);
        } else {
            // No difficulty = open world, clear any stale instance difficulty
            enc.ident.set_difficulty_info(None, None, None);
        }
        let area_id = if event.effect.effect_id != 0 {
            Some(event.effect.effect_id)
        } else {
            None
        };
        let area_name = Some(resolve(event.effect.effect_name).to_string());
        let area_entered_line = Some(event.line_number);
        enc.ident.set_area(area_id, area_name, area_entered_line);

        // Evict stale players that leaked in via TargetSet/TargetCleared
        // between encounters — they'll be re-discovered once combat starts.
        enc.roster.players.retain(|&id, _| id == local_id);
    }

    out.push(GameSignal::AreaEntered {
        area_id: event.effect.effect_id,
        area_name: resolve(event.effect.effect_name).to_string(),
        difficulty_id: event.effect.difficulty_id,
        difficulty_name: resolve(event.effect.difficulty_name).to_string(),
        timestamp: event.timestamp,
    });
}

pub fn update_area_from_event(event: &CombatEvent, cache: &mut SessionCache) {
    let area_changed = event.effect.effect_id != cache.current_area.area_id;
    cache.current_area.area_name = resolve(event.effect.effect_name).to_string();
    cache.current_area.area_id = event.effect.effect_id;
    let server = resolve(event.effect.server);
    if !server.is_empty() {
        cache.current_area.server = server.to_string();
    }
    // Update difficulty: game sends 0 for non-instanced areas and as an initial
    // placeholder before the real value arrives. Only skip the update when staying
    // in the same area (placeholder case); on area change, 0 means open world.
    if event.effect.difficulty_id != 0 {
        cache.current_area.difficulty_id = event.effect.difficulty_id;
        cache.current_area.difficulty_name = resolve(event.effect.difficulty_name).to_string();
    } else if area_changed {
        // New area with no difficulty = open world, clear stale instance difficulty
        cache.current_area.difficulty_id = 0;
        cache.current_area.difficulty_name.clear();
    }
    if area_changed {
        cache.current_area.generation += 1;
        // Evict ability-inferred disciplines at the next encounter boundary
        // (deferred so the outgoing encounter's summary — often finalized by
        // combat timeout well after this AreaEntered — snapshots them first).
        cache.inferred_discipline_eviction_pending = true;
    }
    cache.current_area.entered_at = Some(event.timestamp);
    cache.current_area.entered_at_line = Some(event.line_number);
}

/// Emit `OperationTimerStart` the first time a player is logged inside the
/// area's `timer_start` region. Cheap: exits on the first `None` until the
/// area has a pending start, then only inspects player entities with positions.
pub fn check_operation_timer_start(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    let Some(timer_start) = cache.pending_timer_start() else {
        return;
    };
    let difficulty = Difficulty::from_difficulty_id(cache.current_area.difficulty_id);
    let crossed = [&event.source_entity, &event.target_entity]
        .into_iter()
        .filter(|e| e.entity_type == EntityType::Player && e.log_id != 0)
        .find(|e| e.position.is_some_and(|p| timer_start.matches(difficulty, p)));
    if let Some(player) = crossed {
        cache.mark_timer_start_fired(event.timestamp);
        out.push(GameSignal::OperationTimerStart {
            entity_id: player.log_id,
            timestamp: event.timestamp,
        });
    }
}
