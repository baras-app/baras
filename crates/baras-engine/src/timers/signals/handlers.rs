use chrono::NaiveDateTime;

use crate::dsl::{EntityDefinition, TriggerExt, TriggerKind, seconds};
use crate::fight::{Fight, FightState};
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::{Party, Signal};

use crate::fight::matching::{in_position, matches_source_target_filters};
use crate::timers::{TimerManager, TimerTrigger, TriggerContext};

fn make_context(source_name: Name, target_name: Name) -> Option<TriggerContext> {
    let named = |name: Name| !name.is_empty();
    (named(source_name) || named(target_name)).then_some(TriggerContext {
        source_name,
        target_name,
        caster_number: None,
    })
}

fn get_entities(encounter: &Fight) -> &[EntityDefinition] {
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
    encounter: &Fight,
    kind: TriggerKind,
    signal: &Signal,
    now: NaiveDateTime,
    matches: impl Fn(&TimerTrigger) -> bool,
) {
    let Some((source, target)) = signal.parties() else {
        return;
    };
    let ctx = manager.filter_context(encounter);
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
    encounter: &Fight,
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

pub(in crate::timers) fn handle(manager: &mut TimerManager, encounter: &Fight, signal: &Signal, now: NaiveDateTime) {
    use TriggerKind as K;
    let entities = get_entities(encounter);
    match signal {
        Signal::AbilityActivated {
            ability_id,
            ability_name,
            ..
        } => {
            let (id, name) = (*ability_id as u64, ability_name.as_str());
            on_event(manager, encounter, K::AbilityCast, signal, now, |t| {
                t.matches_ability(id, Some(name))
            });
        }
        Signal::EffectApplied {
            effect_id, effect_name, ..
        } => {
            let (id, name) = (*effect_id as u64, effect_name.as_str());
            on_event(manager, encounter, K::EffectApplied, signal, now, |t| {
                t.matches_effect_applied(id, Some(name))
            });
        }
        Signal::EffectRemoved {
            effect_id, effect_name, ..
        } => {
            let (id, name) = (*effect_id as u64, effect_name.as_str());
            on_event(manager, encounter, K::EffectRemoved, signal, now, |t| {
                t.matches_effect_removed(id, Some(name))
            });
        }
        Signal::DamageTaken {
            ability_id,
            ability_name,
            defense_type_id,
            ..
        } => {
            let (id, name) = (*ability_id as u64, ability_name.as_str());
            on_event(manager, encounter, K::DamageTaken, signal, now, |t| {
                t.matches_damage_taken(id, Some(name), *defense_type_id)
            });
        }
        Signal::HealingDone {
            ability_id,
            ability_name,
            ..
        } => {
            let (id, name) = (*ability_id as u64, ability_name.as_str());
            on_event(manager, encounter, K::HealingTaken, signal, now, |t| {
                t.matches_healing_taken(id, Some(name))
            });
        }
        Signal::ThreatModified {
            ability_id,
            ability_name,
            threat,
            ..
        } => {
            let (id, name) = (*ability_id as u64, ability_name.as_str());
            on_event(manager, encounter, K::ThreatModified, signal, now, |t| {
                t.matches_threat_modified(id, Some(name), *threat)
            });
        }

        Signal::EntityDeath { entity, timestamp, .. } => {
            // The dying entity's position answers both source and target constraints
            let ctx = manager.filter_context(encounter);
            let matches = |t: &TimerTrigger| {
                t.matches_entity_death(entities, entity.npc_id, entity.name.as_str())
                    && in_position(t, &ctx, entity.id, entity.id)
            };
            for def in manager.active_definitions(K::EntityDeath, encounter, now, matches) {
                manager.start_timer(&def, *timestamp, None, None, now);
            }
            // A per-caster bar belongs to its caster
            manager.cancel_caster_timers(entity.id, now);
            manager.cancel_timers_matching(now, matches);
        }
        Signal::NpcFirstSeen { entity, timestamp } => {
            // The appearing NPC's position answers both source and target constraints
            let ctx = manager.filter_context(encounter);
            on_trigger(manager, encounter, K::NpcAppears, *timestamp, now, |t| {
                t.matches_npc_appears(entities, entity.npc_id, entity.name.as_str())
                    && in_position(t, &ctx, entity.id, entity.id)
            });
        }
        // An NPC set its target (a sphere picking a player)
        Signal::TargetChanged {
            source,
            target,
            timestamp,
        } => {
            let ctx = manager.filter_context(encounter);
            let source = Party {
                kind: EntityKind::Npc,
                ..*source
            };
            let matches = |t: &TimerTrigger| {
                t.matches_target_set(entities, source.npc_id, Some(source.name.as_str()))
                    && matches_source_target_filters(t, &ctx, source, *target)
            };
            let names = make_context(source.name, target.name);
            for def in manager.active_definitions(K::TargetSet, encounter, now, matches) {
                manager.start_timer(&def, *timestamp, None, names, now);
            }
            manager.cancel_timers_matching(now, matches);
        }

        Signal::BossHpChanged {
            entity,
            old_hp_percent,
            new_hp_percent,
            timestamp,
            ..
        } => {
            // A dead boss crosses no threshold
            if *new_hp_percent > 0.0 {
                on_trigger(manager, encounter, K::BossHpBelow, *timestamp, now, |t| {
                    t.matches_boss_hp_below(
                        entities,
                        entity.npc_id,
                        entity.name.as_str(),
                        *old_hp_percent,
                        *new_hp_percent,
                    )
                });
            }
            // After a wipe the reset heals the boss
            if encounter.lifecycle.state == FightState::InCombat {
                on_trigger(manager, encounter, K::BossHpAbove, *timestamp, now, |t| {
                    t.matches_boss_hp_above(
                        entities,
                        entity.npc_id,
                        entity.name.as_str(),
                        *old_hp_percent,
                        *new_hp_percent,
                    )
                });
            }
        }
        Signal::PhaseChanged {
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
        Signal::PhaseEndTriggered { phase_id, timestamp } => {
            on_trigger(manager, encounter, K::PhaseEnded, *timestamp, now, |t| {
                t.matches_phase_ended(phase_id)
            });
        }
        Signal::CounterChanged {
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
    encounter: &Fight,
    now: NaiveDateTime,
) {
    let lifecycle = &encounter.lifecycle;
    if lifecycle.state != FightState::InCombat {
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
                && !manager.run.combat_time_started.contains(&d.id)
                && manager.is_definition_active(d, encounter, now)
        })
        .cloned()
        .collect();

    for def in matching {
        let threshold = earliest_combat_time(&def.trigger).unwrap_or(0.0);
        let start_ts = combat_start + seconds::delta(threshold);
        manager.run.combat_time_started.insert(def.id.clone());
        manager.start_timer(&def, start_ts, None, None, now);
    }

    manager.cancel_timers_matching(now, |t| t.is_time_elapsed_met(combat_secs));
}
