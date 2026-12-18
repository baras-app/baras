use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::encounter::roster;
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::phase;

/// Track boss HP changes and evaluate phase transitions.
pub fn handle_boss_hp_and_phases(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    // No active boss encounter
    let Some(enc) = cache.current_encounter() else {
        return;
    };
    let Some(def_idx) = enc.active_boss_idx() else {
        return;
    };

    // Update HP for entities that are boss NPCs.
    // Prefer the target entity's HP snapshot (more accurate for the entity being acted upon).
    // Only fall back to source entity HP if the NPC has no prior HP recorded (first sighting).
    for (entity, is_target) in [(&event.target_entity, true), (&event.source_entity, false)] {
        if entity.entity_type != EntityType::Npc || entity.class_id == 0 {
            continue;
        }

        // Check if this NPC is part of the active boss encounter
        let Some(enc) = cache.current_encounter() else {
            tracing::error!("BUG: encounter missing in handle_boss_hp_and_phases loop");
            continue;
        };
        let def = &enc.boss_definitions()[def_idx];
        if !def.matches_npc_id(entity.class_id) {
            continue;
        }

        // Source entity HP is only used as a fallback when the NPC has no prior HP.
        // Once we have a target-derived HP reading, ignore source snapshots (often stale).
        if !is_target && enc.roster.npc_has_hp(entity.log_id) {
            continue;
        }

        let (current_hp, max_hp) = (entity.health.0, entity.health.1);
        if max_hp <= 0 {
            continue;
        }

        // Update boss state and check if HP changed
        let Some(enc) = cache.current_encounter_mut() else {
            tracing::error!("BUG: encounter missing in handle_boss_hp_and_phases loop (mut)");
            continue;
        };
        if let Some((old_hp, new_hp)) = roster::update_entity_hp(enc, entity.log_id, current_hp, max_hp) {
            out.push(GameSignal::BossHpChanged {
                entity_id: entity.log_id,
                npc_id: entity.class_id,
                entity_name: resolve(entity.name).to_string(),
                current_hp,
                max_hp,
                old_hp_percent: old_hp,
                new_hp_percent: new_hp,
                timestamp: event.timestamp,
            });

            // Check for HP-based phase transitions
            out.extend(phase::check_hp_phase_transitions(
                cache,
                old_hp,
                new_hp,
                entity.class_id,
                resolve(entity.name),
                event.timestamp,
            ));
        }
    }
}
