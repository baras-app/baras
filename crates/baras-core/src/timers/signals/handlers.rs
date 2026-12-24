use chrono::NaiveDateTime;

use crate::combat_log::EntityType;
use crate::context::{IStr, resolve};
use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{EntityDefinition, TriggerExt, TriggerKind};
use crate::encounter::matching::trigger_eval::Party;
use crate::encounter::{CombatEncounter, EncounterState};
use crate::signal_processor::GameSignal;

use crate::encounter::matching::matches_source_target_filters;
use crate::timers::{TimerManager, TimerTrigger, TriggerContext};

fn make_context(source_name: IStr, target_name: IStr) -> Option<TriggerContext> {
    let named = |name| !resolve(name).is_empty();
    (named(source_name) || named(target_name)).then_some(TriggerContext {
        source_name,
        target_name,
        caster_number: None,
    })
}

fn get_entities(encounter: &CombatEncounter) -> &[EntityDefinition] {
    let Some(idx) = encounter.active_boss_idx() else {
        return &[];
    };
    encounter.boss_definitions()[idx].entities.as_slice()
}

// ─── The two shapes of signal ────────────────────────────────────────────────

/// A signal with a source and a target (a cast, an effect, a hit): `matches`
/// and the trigger's source/target filters decide
fn on_event(
    manager: &mut TimerManager,
    encounter: &CombatEncounter,
    kind: TriggerKind,
    signal: &GameSignal,
    now: NaiveDateTime,
    matches: impl Fn(&TimerTrigger) -> bool,
) {
    let Some((mut source, mut target)) = signal.parties() else {
        return;
    };
    let ctx = manager.filter_context(encounter);
    source.pos = ctx.position_of(source.id);
    target.pos = ctx.position_of(target.id);
    let passes = |t: &TimerTrigger| matches(t) && matches_source_target_filters(t, &ctx, source, target);

    let names = make_context(source.name, target.name);
    for def in manager.active_definitions(kind, encounter, now, passes) {
        manager.start_event_timer(&def, signal.timestamp(), source.id, target.id, names, now);
    }
    manager.cancel_timers_matching(now, passes);
}

/// A signal about the fight itself (a phase, a counter, an NPC): `matches` alone decides
fn on_trigger(
    manager: &mut TimerManager,
    encounter: &CombatEncounter,
    kind: TriggerKind,
    timestamp: NaiveDateTime,
    now: NaiveDateTime,
    matches: impl Fn(&TimerTrigger) -> bool,
) {
    for def in manager.active_definitions(kind, encounter, now, &matches) {
        manager.start_timer(&def, timestamp, None, None, now);
    }
    manager.cancel_timers_matching(now, matches);
}

// ─── Per signal ──────────────────────────────────────────────────────────────

pub(in crate::timers) fn handle(
    manager: &mut TimerManager,
    encounter: &CombatEncounter,
    signal: &GameSignal,
    now: NaiveDateTime,
) {
    use TriggerKind as K;
    let entities = get_entities(encounter);
    match signal {
        GameSignal::AbilityActivated {
            ability_id,
            ability_name,
            ..
        } => {
            let (id, name) = (*ability_id as u64, resolve(*ability_name));
            on_event(manager, encounter, K::AbilityCast, signal, now, |t| {
                t.matches_ability(id, Some(name))
            });
        }
        GameSignal::EffectApplied {
            effect_id, effect_name, ..
        } => {
            let (id, name) = (*effect_id as u64, resolve(*effect_name));
            on_event(manager, encounter, K::EffectApplied, signal, now, |t| {
                t.matches_effect_applied(id, Some(name))
            });
        }
        GameSignal::EffectRemoved {
            effect_id, effect_name, ..
        } => {
            let (id, name) = (*effect_id as u64, resolve(*effect_name));
            on_event(manager, encounter, K::EffectRemoved, signal, now, |t| {
                t.matches_effect_removed(id, Some(name))
            });
        }
        GameSignal::DamageTaken {
            ability_id,
            ability_name,
            defense_type_id,
            ..
        } => {
            let (id, name) = (*ability_id as u64, resolve(*ability_name));
            on_event(manager, encounter, K::DamageTaken, signal, now, |t| {
                t.matches_damage_taken(id, Some(name), *defense_type_id)
            });
        }
        GameSignal::HealingDone {
            ability_id,
            ability_name,
            ..
        } => {
            let (id, name) = (*ability_id as u64, resolve(*ability_name));
            on_event(manager, encounter, K::HealingTaken, signal, now, |t| {
                t.matches_healing_taken(id, Some(name))
            });
        }
        GameSignal::ThreatModified {
            ability_id,
            ability_name,
            threat,
            ..
        } => {
            let (id, name) = (*ability_id as u64, resolve(*ability_name));
            on_event(manager, encounter, K::ThreatModified, signal, now, |t| {
                t.matches_threat_modified(id, Some(name), *threat)
            });
        }

        GameSignal::EntityDeath {
            entity_id,
            npc_id,
            entity_name,
            timestamp,
            ..
        } => {
            // The dying entity's position answers both source and target constraints
            let pos = encounter.roster.entity_position(*entity_id);
            let matches = |t: &TimerTrigger| {
                t.matches_entity_death(entities, *npc_id, entity_name)
                    && matches_position_constraints(t.position_constraints(), pos, pos)
            };
            for def in manager.active_definitions(K::EntityDeath, encounter, now, matches) {
                manager.start_timer(&def, *timestamp, None, None, now);
            }
            // A per-caster bar belongs to its caster
            manager.cancel_caster_timers(*entity_id, now);
            manager.cancel_timers_matching(now, matches);
        }
        GameSignal::NpcFirstSeen {
            entity_id,
            npc_id,
            entity_name,
            timestamp,
            ..
        } => {
            // The appearing NPC's position answers both source and target constraints
            let pos = encounter.roster.entity_position(*entity_id);
            on_trigger(manager, encounter, K::NpcAppears, *timestamp, now, |t| {
                t.matches_npc_appears(entities, *npc_id, entity_name)
                    && matches_position_constraints(t.position_constraints(), pos, pos)
            });
        }
        // An NPC set its target (a sphere picking a player)
        GameSignal::TargetChanged {
            source_id,
            source_npc_id,
            source_name,
            target_id,
            target_entity_type,
            target_name,
            target_npc_id,
            timestamp,
            ..
        } => {
            let name = resolve(*source_name);
            let ctx = manager.filter_context(encounter);
            let source = Party {
                id: *source_id,
                entity_type: EntityType::Npc,
                name: *source_name,
                npc_id: *source_npc_id,
                pos: ctx.position_of(*source_id),
            };
            let target = Party {
                id: *target_id,
                entity_type: *target_entity_type,
                name: *target_name,
                npc_id: *target_npc_id,
                pos: ctx.position_of(*target_id),
            };
            let matches = |t: &TimerTrigger| {
                t.matches_target_set(entities, *source_npc_id, Some(name))
                    && matches_source_target_filters(t, &ctx, source, target)
            };
            let names = make_context(*source_name, *target_name);
            for def in manager.active_definitions(K::TargetSet, encounter, now, matches) {
                manager.start_timer(&def, *timestamp, None, names, now);
            }
            manager.cancel_timers_matching(now, matches);
        }

        GameSignal::BossHpChanged {
            npc_id,
            entity_name,
            old_hp_percent,
            new_hp_percent,
            timestamp,
            ..
        } => {
            // A dead boss crosses no threshold
            if *new_hp_percent > 0.0 {
                on_trigger(manager, encounter, K::BossHpBelow, *timestamp, now, |t| {
                    t.matches_boss_hp_below(entities, *npc_id, entity_name, *old_hp_percent, *new_hp_percent)
                });
            }
            // After a wipe the reset heals the boss
            if encounter.lifecycle.state == EncounterState::InCombat {
                on_trigger(manager, encounter, K::BossHpAbove, *timestamp, now, |t| {
                    t.matches_boss_hp_above(entities, *npc_id, entity_name, *old_hp_percent, *new_hp_percent)
                });
            }
        }
        GameSignal::PhaseChanged {
            new_phase, timestamp, ..
        } => {
            on_trigger(manager, encounter, K::PhaseEntered, *timestamp, now, |t| {
                t.matches_phase_entered(new_phase)
            });
            // Every definition indexed under any-phase-change starts
            for def in manager.active_definitions(K::AnyPhaseChange, encounter, now, |_| true) {
                manager.start_timer(&def, *timestamp, None, None, now);
            }
            manager.cancel_timers_matching(now, |t| t.is_any_phase_change());
        }
        // A phase's end trigger fired (may be before the phase actually changes)
        GameSignal::PhaseEndTriggered { phase_id, timestamp } => {
            on_trigger(manager, encounter, K::PhaseEnded, *timestamp, now, |t| {
                t.matches_phase_ended(phase_id)
            });
        }
        GameSignal::CounterChanged {
            counter_id,
            old_value,
            new_value,
            timestamp,
            ..
        } => {
            let reaches = |t: &TimerTrigger| t.matches_counter_reaches(counter_id, *old_value, *new_value);
            let changes = |t: &TimerTrigger| t.matches_counter_changes(counter_id);
            // Both kinds start before either cancels
            for def in manager.active_definitions(K::CounterReaches, encounter, now, reaches) {
                manager.start_timer(&def, *timestamp, None, None, now);
            }
            for def in manager.active_definitions(K::CounterChanges, encounter, now, changes) {
                manager.start_timer(&def, *timestamp, None, None, now);
            }
            manager.cancel_timers_matching(now, reaches);
            manager.cancel_timers_matching(now, changes);
        }

        _ => {}
    }
}

/// The earliest combat time any branch of the trigger waits for
fn earliest_combat_time(trigger: &TimerTrigger) -> Option<f32> {
    match trigger {
        TimerTrigger::AnyOf { conditions } => conditions.iter().filter_map(earliest_combat_time).reduce(f32::min),
        _ => trigger.combat_time_threshold(),
    }
}

/// Called on every tick and signal; `start_timer` ignores already-active timers. Starts are backdated to
/// `enter_combat_time + threshold` so remaining time is right whenever definitions loaded.
pub(in crate::timers) fn handle_combat_time_triggers(
    manager: &mut TimerManager,
    encounter: &CombatEncounter,
    now: NaiveDateTime,
) {
    let lifecycle = &encounter.lifecycle;
    if lifecycle.state != EncounterState::InCombat {
        return;
    }
    let combat_secs = lifecycle.combat_time_secs;
    let Some(combat_start) = lifecycle.enter_combat_time else {
        return;
    };

    // Skip definitions already started this combat (prevents re-creation after cancel)
    let matching: Vec<_> = manager
        .definitions_for_kind(TriggerKind::CombatTime)
        .iter()
        .filter(|d| {
            d.trigger.is_combat_time_met(combat_secs)
                && !manager.combat_time_started.contains(&d.id)
                && manager.is_definition_active(d, encounter, now)
        })
        .cloned()
        .collect();

    for def in matching {
        let threshold = earliest_combat_time(&def.trigger).unwrap_or(0.0);
        let start_ts = combat_start + chrono::Duration::milliseconds((threshold * 1000.0) as i64);
        manager.combat_time_started.insert(def.id.clone());
        manager.start_timer(&def, start_ts, None, None, now);
    }

    manager.cancel_timers_matching(now, |t| t.is_time_elapsed_met(combat_secs));
}

pub(in crate::timers) fn clear_combat_timers(manager: &mut TimerManager) {
    manager.active_timers.clear();
    manager.cues.clear();
    manager.combat_time_started.clear();
    manager.casters.clear();
    if let Some(reactive) = &mut manager.reactive {
        reactive.reset();
    }
    manager.active_encounter_id = None;
}
