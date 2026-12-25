use crate::dsl::BossEncounterDefinitionExt;
use crate::encounter::matching::trigger_eval::FilterContext;
use crate::encounter::{EncounterState, mechanics};
use crate::log::{CombatEvent, EntityType};
use crate::session::Session;
use crate::signal::GameSignal;

use super::line_trigger::line_fires;

/// Entity-based detection runs first; encounter_trigger is a fallback.
pub fn detect_boss(event: &CombatEvent, cache: &mut Session, out: &mut Vec<GameSignal>) {
    let entities_to_check = [&event.source_entity, &event.target_entity];
    // Only NPCs registered in the encounter (engaged in combat) count
    let registered = {
        let enc = cache.current_encounter();
        if enc.active_boss_idx().is_some()
            || enc.lifecycle.state != EncounterState::InCombat
            || enc.boss_definitions().is_empty()
        {
            return;
        }
        entities_to_check.map(|e| enc.roster.npcs.contains_key(&e.log_id))
    };

    // ─── Entity-based detection ───────────────────────────────────────────
    for (entity, is_registered) in entities_to_check.into_iter().zip(registered) {
        if entity.entity_type != EntityType::Npc || entity.class_id == 0 || !is_registered {
            continue;
        }
        if let Some(idx) = detect_boss_encounter(cache, entity.class_id) {
            activate_boss(idx, entity.log_id, entity.class_id, cache, out, event);
            return;
        }
    }

    // ─── Trigger-based detection ──────────────────────────────────────────
    // With encounter_trigger_fallback_secs the match is deferred until the window passes without a more-specific
    // trigger, so two definitions can share an event type and differ by a specific value.
    let (immediate_idx, pending_idx) = {
        let enc = cache.current_encounter();
        let local_player_id = cache.local_player_id();
        let defs = enc.boss_definitions_arc();
        let empty_boss_ids = std::collections::HashSet::new();
        let mut immediate = None;
        let mut pending = None;
        for (idx, def) in defs.iter().enumerate() {
            let Some(trigger) = def.encounter_trigger.as_ref() else {
                continue;
            };
            if !def.enabled {
                continue;
            }
            let filter_ctx = FilterContext {
                entities: &def.entities,
                local_player_id,
                current_target_id: None,
                boss_entity_ids: &empty_boss_ids,
                entity_positions: enc.roster.entity_positions(),
                pvp_factions: enc.pvp_faction_context(),
            };
            if line_fires(trigger, event, &filter_ctx) {
                if def.encounter_trigger_fallback_secs.is_some() {
                    pending = Some(idx);
                } else {
                    immediate = Some(idx);
                    break;
                }
            }
        }
        (immediate, pending)
    };

    if let Some(idx) = pending_idx {
        let enc = cache.current_encounter_mut();
        enc.ident.boss_encounter_triggers_pending.insert(idx);
    }

    if let Some(idx) = immediate_idx
        && activate_boss_by_idx(cache, idx)
    {
        let (entity_id, npc_id) = (event.source_entity.log_id, event.source_entity.class_id);
        activate_boss(idx, entity_id, npc_id, cache, out, event);
        return;
    }

    // ─── Fallback timeout detection ───────────────────────────────────────
    // Only if the encounter_trigger was seen (pending above) and no higher-priority trigger claimed the encounter.
    let fallback_idx = {
        let enc = cache.current_encounter();
        if enc.ident.boss_encounter_triggers_pending.is_empty() {
            return;
        }
        let combat_secs = enc.lifecycle.compute_combat_time_secs(event.timestamp).unwrap_or(0.0);
        let defs = enc.boss_definitions_arc();
        defs.iter().enumerate().find_map(|(idx, def)| {
            let threshold = def.encounter_trigger_fallback_secs?;
            if def.enabled && combat_secs >= threshold && enc.ident.boss_encounter_triggers_pending.contains(&idx) {
                Some(idx)
            } else {
                None
            }
        })
    };

    if let Some(idx) = fallback_idx
        && activate_boss_by_idx(cache, idx)
    {
        let (entity_id, npc_id) = (event.source_entity.log_id, event.source_entity.class_id);
        activate_boss(idx, entity_id, npc_id, cache, out, event);
    }
}

/// Matches entities with `triggers_encounter` (defaults to `is_boss`), so trash can detect areas where groups wipe
/// before the boss.
fn detect_boss_encounter(cache: &mut Session, npc_class_id: i64) -> Option<usize> {
    let enc = cache.current_encounter_mut();

    // Never switch mid-fight
    if enc.active_boss_idx().is_some() {
        return enc.active_boss_idx();
    }

    for (idx, def) in enc.boss_definitions().iter().enumerate() {
        if def.enabled && def.encounter_trigger_ids().any(|id| id == npc_class_id) {
            enc.ident.set_active_boss_idx(Some(idx));
            return Some(idx);
        }
    }

    None
}

/// False if a boss is already active or no encounter exists.
fn activate_boss_by_idx(cache: &mut Session, idx: usize) -> bool {
    let enc = cache.current_encounter_mut();
    if enc.active_boss_idx().is_some() {
        return false;
    }
    enc.ident.set_active_boss_idx(Some(idx));
    true
}

/// Assumes the active boss index has already been set on the encounter.
fn activate_boss(
    idx: usize,
    entity_id: i64,
    npc_id: i64,
    cache: &mut Session,
    out: &mut Vec<GameSignal>,
    event: &CombatEvent,
) {
    let enc = cache.current_encounter_mut();
    let def = &enc.boss_definitions()[idx];
    let challenges = def.challenges.clone();
    let counters = def.counters.clone();
    let entities = def.entities.clone();
    let npc_ids: Vec<i64> = def.boss_npc_ids().collect();
    let def_id = def.id.clone();
    let boss_name = def.name.clone();
    let initial_phase = def.initial_phase(enc.ident.difficulty).cloned();

    enc.ident.boss_encounter_triggers_pending.clear();
    let current_difficulty = enc.ident.difficulty.as_ref();
    enc.challenges.start(
        challenges,
        entities,
        npc_ids.clone(),
        event.timestamp,
        current_difficulty,
    );
    if let Some(ref initial) = initial_phase {
        enc.challenges.set_phase(&initial.id, event.timestamp);
    }

    tracing::info!(fight = enc.id, boss = %boss_name, npc = npc_id, at = %event.timestamp, "Boss detected");
    out.push(GameSignal::BossEncounterDetected {
        definition_id: def_id.clone(),
        boss_name,
        entity_id,
        npc_id,
        boss_npc_class_ids: npc_ids,
        timestamp: event.timestamp,
    });

    if let Some(ref initial) = initial_phase {
        mechanics::set_phase(enc, &initial.id, event.timestamp);
        enc.mechanics
            .reset_counters_to_initial(&initial.resets_counters, &counters);
        out.push(GameSignal::PhaseChanged {
            boss_id: def_id,
            old_phase: None,
            new_phase: initial.id.clone(),
            timestamp: event.timestamp,
        });
    }
}
