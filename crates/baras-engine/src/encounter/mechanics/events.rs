use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::encounter::roster;
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::phase;

pub fn handle_boss_hp_and_phases(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    let enc = cache.current_encounter();
    let Some(def_idx) = enc.active_boss_idx() else {
        return;
    };

    // Prefer the target's HP snapshot; the source's only for an NPC with no HP yet (source snapshots are often stale)
    for (entity, is_target) in [(&event.target_entity, true), (&event.source_entity, false)] {
        if entity.entity_type != EntityType::Npc || entity.class_id == 0 {
            continue;
        }

        let enc = cache.current_encounter();
        let def = &enc.boss_definitions()[def_idx];
        if !def.matches_npc_id(entity.class_id) {
            continue;
        }

        if !is_target && enc.roster.npc_has_hp(entity.log_id) {
            continue;
        }

        let (current_hp, max_hp) = (entity.health.0, entity.health.1);
        if max_hp <= 0 {
            continue;
        }

        let enc = cache.current_encounter_mut();
        if let Some((old_hp, new_hp)) =
            roster::update_entity_hp(enc, entity.log_id, current_hp, max_hp, event.timestamp)
        {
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
