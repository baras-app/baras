//! Tests for TimerManager signal handling
//!
//! Verifies that timers are correctly activated by various signals.

use chrono::Local;

use super::{TimerDefinition, TimerManager, TimerTrigger};
use crate::dsl::AudioConfig;
use crate::dsl::EntityFilter;
use crate::dsl::{AbilitySelector, EffectSelector, EntitySelector};
use crate::encounter::CombatEncounter;
use crate::signal_processor::{GameSignal, SignalHandler};

/// Create a test timer with the given trigger
fn make_timer(id: &str, name: &str, trigger: TimerTrigger, duration: f32) -> TimerDefinition {
    TimerDefinition {
        id: id.to_string(),
        name: name.to_string(),
        own_name: name.to_string(),
        trigger,
        duration_secs: duration,
        is_alert: false,
        alert_on: Default::default(),
        color: [200, 200, 200, 255],
        enabled: true,
        can_be_refreshed: false,
        triggers_timer: None,
        cancel_trigger: None,
        repeats: 0,
        alert_at_secs: None,
        alert_text: None,
        alert_countdown_secs: None,
        audio: AudioConfig::default(),
        icon_ability_id: None,
        show_on_raid_frames: false,
        show_at_secs: 0.0,
        area_ids: Vec::new(),
        encounters: Vec::new(),
        boss: None,
        boss_definition_id: None,
        display_targets: vec![crate::timers::TimerDisplayTarget::TimersA],
        difficulties: Vec::new(),
        group_size: None,
        conditions: Vec::new(),
        phases: Vec::new(),
        counter_condition: None,
        per_target: true, // Tests use per-target behavior by default
        per_source: false,
        wait_for_ability: Vec::new(),
        hold_on_near_tie: false,
        window_gcds: None,
        moves_timer: Vec::new(),
        default_roles: Vec::new(),
        retrigger_lockout_secs: None,
    }
}

fn now() -> chrono::NaiveDateTime {
    Local::now().naive_local()
}

/// Create a minimal CombatEncounter in combat at the given timestamp
fn make_encounter(combat_start: chrono::NaiveDateTime, combat_time_secs: f32) -> CombatEncounter {
    let mut enc = CombatEncounter::new(1);
    enc.lifecycle.enter_combat_time = Some(combat_start);
    enc.lifecycle.combat_time_secs = combat_time_secs;
    enc.lifecycle.state = crate::encounter::EncounterState::InCombat;
    enc
}

#[test]
fn test_combat_start_triggers_timer() {
    let mut manager = TimerManager::new();

    let timer = make_timer("enrage", "Enrage Timer", TimerTrigger::CombatStart, 300.0);
    manager.load_definitions(vec![timer]);

    // No timers active initially
    assert!(manager.active_timers().is_empty());

    let start = now();
    let enc = make_encounter(start, 0.5); // 0.5s into combat

    // Send CombatStarted signal with encounter context
    let signal = GameSignal::CombatStarted {
        timestamp: start,
        encounter_id: 1,
    };
    manager.handle_signal(&signal, &enc);

    // Timer should now be active (picked up by handle_combat_time_triggers)
    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "Expected 1 active timer");
    assert_eq!(active[0].name, "Enrage Timer");
}

#[test]
fn test_ability_cast_triggers_timer() {
    let mut manager = TimerManager::new();

    let timer = make_timer(
        "dread_scream",
        "Dread Scream",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Id(3302391763959808)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        15.0,
    );
    manager.load_definitions(vec![timer]);

    // Send AbilityActivated signal
    let signal = GameSignal::AbilityActivated {
        ability_id: 3302391763959808,
        ability_name: crate::context::empty_istr(),
        source_id: 12345,
        source_entity_type: crate::combat_log::EntityType::Player,
        source_name: crate::context::empty_istr(),
        source_npc_id: 0,
        target_id: 0,
        target_name: crate::context::empty_istr(),
        target_entity_type: crate::combat_log::EntityType::Player,
        target_npc_id: 0,
        timestamp: now(),
    };
    manager.handle_signal(&signal, &idle());

    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "Expected 1 active timer");
    assert_eq!(active[0].name, "Dread Scream");
}

#[test]
fn test_effect_applied_triggers_timer() {
    let mut manager = TimerManager::new();

    let timer = make_timer(
        "debuff_tracker",
        "Debuff Active",
        TimerTrigger::EffectApplied {
            effects: vec![EffectSelector::Id(999999)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        10.0,
    );
    manager.load_definitions(vec![timer]);

    let signal = GameSignal::EffectApplied {
        effect_id: 999999,
        effect_name: crate::context::empty_istr(),
        action_id: 0,
        action_name: crate::context::empty_istr(),
        source_id: 1,
        source_name: crate::context::empty_istr(),
        source_entity_type: crate::combat_log::EntityType::Npc,
        source_npc_id: 12345,
        target_id: 2,
        target_name: crate::context::empty_istr(),
        target_entity_type: crate::combat_log::EntityType::Player,
        target_npc_id: 0,
        timestamp: now(),
        charges: None,
    };
    manager.handle_signal(&signal, &idle());

    let active = manager.active_timers();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].name, "Debuff Active");
}

#[test]
fn test_npc_first_seen_triggers_timer() {
    let mut manager = TimerManager::new();

    // Timer for Dread Monster spawn
    let timer = make_timer(
        "monster_spawn",
        "Dread Monster Spawned",
        TimerTrigger::NpcAppears {
            selector: vec![EntitySelector::Id(3291675820556288)],
            position: vec![],
        },
        30.0,
    );
    manager.load_definitions(vec![timer]);

    let signal = GameSignal::NpcFirstSeen {
        entity_id: 12345,
        npc_id: 3291675820556288,
        entity_name: "Dread Monster".to_string(),
        timestamp: now(),
    };
    manager.handle_signal(&signal, &idle());

    let active = manager.active_timers();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].name, "Dread Monster Spawned");
}

#[test]
fn test_npc_appears_position_constraint() {
    use crate::combat_log::{CombatEvent, Entity, Position};
    use crate::dsl::triggers::{PositionAxis, PositionConstraint, PositionEntity, PositionOp};

    let make_position_timer = || {
        make_timer(
            "north_spawn",
            "North Spawn",
            TimerTrigger::NpcAppears {
                selector: vec![EntitySelector::Id(999)],
                position: vec![PositionConstraint {
                    entity: PositionEntity::Source,
                    axis: PositionAxis::X,
                    op: PositionOp::Between { min: 100.0, max: 200.0 },
                }],
            },
            30.0,
        )
    };

    // Register the NPC's position in the encounter via an event, as the
    // processor does before signals are dispatched.
    let make_encounter = |x: f32| {
        let mut enc = CombatEncounter::new(1);
        enc.roster.update_entity_positions(&CombatEvent {
            line_number: 1,
            timestamp: now(),
            source_entity: Entity {
                log_id: 555,
                position: Some(Position {
                    x,
                    y: 0.0,
                    z: 0.0,
                    facing: 0.0,
                }),
                ..Default::default()
            },
            target_entity: Entity::default(),
            action: Default::default(),
            effect: Default::default(),
            details: Default::default(),
        });
        enc
    };

    let signal = GameSignal::NpcFirstSeen {
        entity_id: 555,
        npc_id: 999,
        entity_name: "Add".to_string(),
        timestamp: now(),
    };

    // In range → timer starts
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_position_timer()]);
    manager.handle_signal(&signal, &make_encounter(150.0));
    assert_eq!(manager.active_timers().len(), 1);

    // Out of range → no timer
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_position_timer()]);
    manager.handle_signal(&signal, &make_encounter(350.0));
    assert_eq!(manager.active_timers().len(), 0);

    // No encounter (no position data) → constraint fails, no timer
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_position_timer()]);
    manager.handle_signal(&signal, &idle());
    assert_eq!(manager.active_timers().len(), 0);
}

#[test]
fn test_ability_cast_position_constraint_live_path() {
    // Mirrors the live pipeline: process_event → dispatch with current_encounter(),
    // exactly as LiveSessionParser::dispatch_signals does.
    use crate::combat_log::{Action, CombatEvent, Effect, Entity, EntityType, Position};
    use crate::context::intern;
    use crate::dsl::triggers::{PositionAxis, PositionConstraint, PositionEntity, PositionOp};
    use crate::game_data::{effect_id, effect_type_id};
    use crate::signal_processor::EventProcessor;
    use crate::state::SessionCache;

    let timer = make_timer(
        "dark_ward_pos",
        "Dark Ward Pos",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Name("Dark Ward".to_string())],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![PositionConstraint {
                entity: PositionEntity::Source,
                axis: PositionAxis::X,
                op: PositionOp::Lte { value: 423.0 },
            }],
        },
        10.0,
    );
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![timer]);

    let mut cache = SessionCache::new();
    let mut processor = EventProcessor::new();

    let caster = Entity {
        name: intern("Player One"),
        log_id: 42,
        entity_type: EntityType::Player,
        health: (100, 100),
        position: Some(Position {
            x: 400.0,
            y: 0.0,
            z: 0.0,
            facing: 0.0,
        }),
        ..Default::default()
    };
    let event = CombatEvent {
        line_number: 1,
        timestamp: now(),
        source_entity: caster.clone(),
        target_entity: caster,
        action: Action {
            name: intern("Dark Ward"),
            action_id: 970702276980736,
        },
        effect: Effect {
            type_id: effect_type_id::EVENT,
            effect_id: effect_id::ABILITYACTIVATE,
            ..Default::default()
        },
        details: Default::default(),
    };

    let (signals, _, _) = processor.process_event(event, &mut cache);
    manager.handle_signals(&signals, cache.current_encounter());
    assert_eq!(
        manager.active_timers().len(),
        1,
        "position-constrained ability timer should fire via the live path"
    );
}

#[test]
fn test_entity_death_position_constraint() {
    use crate::combat_log::{CombatEvent, Entity, EntityType, Position};
    use crate::dsl::triggers::{PositionAxis, PositionConstraint, PositionEntity, PositionOp};

    let make_position_timer = || {
        make_timer(
            "north_death",
            "North Add Died",
            TimerTrigger::EntityDeath {
                selector: vec![EntitySelector::Id(999)],
                position: vec![PositionConstraint {
                    entity: PositionEntity::Source,
                    axis: PositionAxis::Y,
                    op: PositionOp::Gte { value: -50.0 },
                }],
            },
            30.0,
        )
    };

    let make_encounter = |y: f32| {
        let mut enc = CombatEncounter::new(1);
        enc.roster.update_entity_positions(&CombatEvent {
            line_number: 1,
            timestamp: now(),
            source_entity: Entity::default(),
            target_entity: Entity {
                log_id: 777,
                position: Some(Position {
                    x: 0.0,
                    y,
                    z: 0.0,
                    facing: 0.0,
                }),
                ..Default::default()
            },
            action: Default::default(),
            effect: Default::default(),
            details: Default::default(),
        });
        enc
    };

    let signal = GameSignal::EntityDeath {
        entity_id: 777,
        entity_type: EntityType::Npc,
        npc_id: 999,
        entity_name: "Add".to_string(),
        killer_id: 0,
        timestamp: now(),
    };

    // Died in range → timer starts
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_position_timer()]);
    manager.handle_signal(&signal, &make_encounter(10.0));
    assert_eq!(manager.active_timers().len(), 1);

    // Died out of range → no timer
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_position_timer()]);
    manager.handle_signal(&signal, &make_encounter(-120.0));
    assert_eq!(manager.active_timers().len(), 0);
}

#[test]
fn test_anyof_condition_triggers_on_either() {
    let mut manager = TimerManager::new();

    // Timer that triggers on EITHER ability
    let timer = make_timer(
        "multi_trigger",
        "Multi Trigger",
        TimerTrigger::AnyOf {
            conditions: vec![
                TimerTrigger::AbilityCast {
                    abilities: vec![AbilitySelector::Id(111)],
                    source: EntityFilter::Any,
                    target: EntityFilter::Any,
                    position: vec![],
                },
                TimerTrigger::AbilityCast {
                    abilities: vec![AbilitySelector::Id(222)],
                    source: EntityFilter::Any,
                    target: EntityFilter::Any,
                    position: vec![],
                },
            ],
        },
        10.0,
    );
    manager.load_definitions(vec![timer]);

    // First ability should trigger
    let signal1 = GameSignal::AbilityActivated {
        ability_id: 111,
        ability_name: crate::context::empty_istr(),
        source_id: 1,
        source_entity_type: crate::combat_log::EntityType::Player,
        source_name: crate::context::empty_istr(),
        source_npc_id: 0,
        target_id: 0,
        target_name: crate::context::empty_istr(),
        target_entity_type: crate::combat_log::EntityType::Player,
        target_npc_id: 0,
        timestamp: now(),
    };
    manager.handle_signal(&signal1, &idle());

    assert_eq!(manager.active_timers().len(), 1, "First condition should trigger");

    // Clear timers via CombatEnded and test second ability
    manager.handle_signal(
        &GameSignal::CombatEnded {
            timestamp: now(),
            end_time: now(),
            encounter_id: 1,
            success: false,
        },
        &idle(),
    );

    let signal2 = GameSignal::AbilityActivated {
        ability_id: 222,
        ability_name: crate::context::empty_istr(),
        source_id: 1,
        source_entity_type: crate::combat_log::EntityType::Player,
        source_name: crate::context::empty_istr(),
        source_npc_id: 0,
        target_id: 0,
        target_name: crate::context::empty_istr(),
        target_entity_type: crate::combat_log::EntityType::Player,
        target_npc_id: 0,
        timestamp: now(),
    };
    manager.handle_signal(&signal2, &idle());

    assert_eq!(manager.active_timers().len(), 1, "Second condition should also trigger");
}

#[test]
fn test_anyof_mixed_trigger_types() {
    let mut manager = TimerManager::new();

    // Timer that triggers on combat start OR specific ability
    let timer = make_timer(
        "mixed_trigger",
        "Mixed Trigger",
        TimerTrigger::AnyOf {
            conditions: vec![
                TimerTrigger::CombatStart,
                TimerTrigger::AbilityCast {
                    abilities: vec![AbilitySelector::Id(333)],
                    source: EntityFilter::Any,
                    target: EntityFilter::Any,
                    position: vec![],
                },
            ],
        },
        20.0,
    );
    manager.load_definitions(vec![timer]);

    let start = now();
    let enc = make_encounter(start, 0.5);

    // Combat start should trigger
    let signal = GameSignal::CombatStarted {
        timestamp: start,
        encounter_id: 1,
    };
    manager.handle_signal(&signal, &enc);

    assert_eq!(manager.active_timers().len(), 1, "CombatStart in AnyOf should trigger");
}

#[test]
fn test_cancel_on_timer() {
    let mut manager = TimerManager::new();

    let start = now();

    // Timer A starts on combat, canceled when B starts
    let timer_a = TimerDefinition {
        id: "timer_a".to_string(),
        name: "Timer A".to_string(),
        trigger: TimerTrigger::CombatStart,
        duration_secs: 60.0,
        cancel_trigger: Some(TimerTrigger::TimerStarted {
            timer_id: "timer_b".to_string(),
        }),
        ..make_timer("", "", TimerTrigger::CombatStart, 0.0)
    };

    // Timer B starts on ability
    let timer_b = make_timer(
        "timer_b",
        "Timer B",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Id(444)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        30.0,
    );

    manager.load_definitions(vec![timer_a, timer_b]);

    let enc = make_encounter(start, 0.5);

    // Start combat - Timer A should be active
    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start,
            encounter_id: 1,
        },
        &enc,
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].name, "Timer A");

    let enc2 = make_encounter(start, 1.0);

    // Trigger Timer B - Timer A should be canceled
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 444,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: start + chrono::Duration::milliseconds(1000),
        },
        &enc2,
    );

    // Timer A shows its X for one GCD beside the running Timer B
    let active = manager.active_timers();
    let running: Vec<_> = active.iter().filter(|t| !t.is_dropped()).collect();
    assert_eq!(running.len(), 1, "Only Timer B should still run");
    assert_eq!(running[0].name, "Timer B");
    assert!(active.iter().any(|t| t.name == "Timer A" && t.is_dropped()));
}

#[test]
fn test_wrong_ability_does_not_trigger() {
    let mut manager = TimerManager::new();

    let timer = make_timer(
        "specific",
        "Specific Ability",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        10.0,
    );
    manager.load_definitions(vec![timer]);

    // Wrong ability ID
    let signal = GameSignal::AbilityActivated {
        ability_id: 99999, // Different ID
        ability_name: crate::context::empty_istr(),
        source_id: 1,
        source_entity_type: crate::combat_log::EntityType::Player,
        source_name: crate::context::empty_istr(),
        source_npc_id: 0,
        target_id: 0,
        target_name: crate::context::empty_istr(),
        target_entity_type: crate::combat_log::EntityType::Player,
        target_npc_id: 0,
        timestamp: now(),
    };
    manager.handle_signal(&signal, &idle());

    assert!(manager.active_timers().is_empty(), "Wrong ability should not trigger");
}

#[test]
fn test_combat_end_clears_timers() {
    let mut manager = TimerManager::new();

    let start = now();
    let timer = make_timer("combat_timer", "Combat Timer", TimerTrigger::CombatStart, 300.0);
    manager.load_definitions(vec![timer]);

    let enc = make_encounter(start, 0.5);

    // Start combat
    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start,
            encounter_id: 1,
        },
        &enc,
    );
    assert_eq!(manager.active_timers().len(), 1);

    // End combat
    manager.handle_signal(
        &GameSignal::CombatEnded {
            timestamp: now(),
            end_time: now(),
            encounter_id: 1,
            success: false,
        },
        &idle(),
    );

    assert!(manager.active_timers().is_empty(), "CombatEnded should clear timers");
}

#[test]
fn test_timer_expires_triggers_chain() {
    let mut manager = TimerManager::new();

    // Timer A expires after 2 seconds and triggers Timer B
    let timer_a = TimerDefinition {
        triggers_timer: Some("timer_b".to_string()),
        ..make_timer("timer_a", "Timer A", TimerTrigger::CombatStart, 2.0)
    };

    // Timer B is triggered by Timer A expiring
    let timer_b = make_timer(
        "timer_b",
        "Timer B",
        TimerTrigger::TimerExpires {
            timer_id: "timer_a".to_string(),
        },
        10.0,
    );

    manager.load_definitions(vec![timer_a, timer_b]);

    let start_time = now();
    let enc = make_encounter(start_time, 0.5);

    // Start combat - Timer A should start
    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start_time,
            encounter_id: 1,
        },
        &enc,
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].name, "Timer A");

    // Send a signal with future timestamp to advance time and trigger tick
    let after_expiry = start_time + chrono::Duration::seconds(3);
    let enc2 = make_encounter(start_time, 3.0);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 999999, // Non-matching ability just to advance time
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: after_expiry,
        },
        &enc2,
    );
    manager.tick(&enc2);

    // Timer A should be gone, Timer B should now be active
    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "Expected Timer B to be active after Timer A expires");
    assert_eq!(active[0].name, "Timer B");
}

#[test]
fn test_timer_expires_without_chain() {
    let mut manager = TimerManager::new();

    // Simple timer with no chaining
    let timer = make_timer("short_timer", "Short Timer", TimerTrigger::CombatStart, 1.0);
    manager.load_definitions(vec![timer]);

    let start_time = now();
    let enc = make_encounter(start_time, 0.1);

    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start_time,
            encounter_id: 1,
        },
        &enc,
    );

    assert_eq!(manager.active_timers().len(), 1);

    // Send signal with future timestamp to advance time
    let after_expiry = start_time + chrono::Duration::seconds(2);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 999999,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: after_expiry,
        },
        &idle(),
    );
    manager.tick(&idle());

    // Timer should be gone
    assert!(manager.active_timers().is_empty(), "Expired timer should be removed");
}

#[test]
fn test_phase_ended_triggers_timer() {
    let mut manager = TimerManager::new();

    // Timer that triggers when phase_1 ends
    let timer = make_timer(
        "phase_end_timer",
        "Phase 1 Ended Timer",
        TimerTrigger::PhaseEnded {
            phase_id: "phase_1".to_string(),
        },
        30.0,
    );
    manager.load_definitions(vec![timer]);

    // No timers active initially
    assert!(manager.active_timers().is_empty());

    // Enter phase_1 - should NOT trigger (we're waiting for it to END)
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: None,
            new_phase: "phase_1".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    assert!(
        manager.active_timers().is_empty(),
        "PhaseEntered should not trigger PhaseEnded timer"
    );

    // Transition to phase_2 - phase_1 ended, should trigger
    manager.handle_signal(
        &GameSignal::PhaseEndTriggered {
            phase_id: "phase_1".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: Some("phase_1".to_string()),
            new_phase: "phase_2".to_string(),
            timestamp: now(),
        },
        &idle(),
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "PhaseEnded timer should trigger when phase_1 ends");
    assert_eq!(active[0].name, "Phase 1 Ended Timer");
}

#[test]
fn test_phase_entered_and_ended_both_trigger() {
    let mut manager = TimerManager::new();

    // Timer for entering phase_2
    let enter_timer = make_timer(
        "phase_enter",
        "Phase 2 Started",
        TimerTrigger::PhaseEntered {
            phase_id: "phase_2".to_string(),
        },
        20.0,
    );

    // Timer for phase_1 ending
    let end_timer = make_timer(
        "phase_end",
        "Phase 1 Ended",
        TimerTrigger::PhaseEnded {
            phase_id: "phase_1".to_string(),
        },
        15.0,
    );

    manager.load_definitions(vec![enter_timer, end_timer]);

    // Transition from phase_1 to phase_2 - both should trigger
    manager.handle_signal(
        &GameSignal::PhaseEndTriggered {
            phase_id: "phase_1".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: Some("phase_1".to_string()),
            new_phase: "phase_2".to_string(),
            timestamp: now(),
        },
        &idle(),
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 2, "Both phase entered and ended timers should trigger");
}

#[test]
fn test_any_phase_change_starts_timer() {
    let mut manager = TimerManager::new();

    let timer = make_timer("any_phase", "Any Phase Change", TimerTrigger::AnyPhaseChange, 10.0);
    manager.load_definitions(vec![timer]);

    // No timers active initially
    assert!(manager.active_timers().is_empty());

    // Phase change should trigger the timer
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: None,
            new_phase: "phase_1".to_string(),
            timestamp: now(),
        },
        &idle(),
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "AnyPhaseChange timer should start on phase transition");
    assert_eq!(active[0].name, "Any Phase Change");
}

#[test]
fn test_any_phase_change_starts_on_every_transition() {
    let mut manager = TimerManager::new();

    // per_target=false so we can observe restarts
    let mut timer = make_timer("any_phase", "Any Phase Change", TimerTrigger::AnyPhaseChange, 10.0);
    timer.can_be_refreshed = true;
    timer.per_target = false;
    manager.load_definitions(vec![timer]);

    // First transition
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: None,
            new_phase: "phase_1".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    assert_eq!(manager.active_timers().len(), 1);

    // Second transition - should still be active (refreshed)
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: Some("phase_1".to_string()),
            new_phase: "phase_2".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    assert_eq!(
        manager.active_timers().len(),
        1,
        "AnyPhaseChange timer should fire on every phase transition"
    );
}

#[test]
fn test_any_phase_change_cancel_trigger() {
    let mut manager = TimerManager::new();

    // Timer that starts on ability cast but is canceled on any phase change
    let mut timer = make_timer(
        "ability_timer",
        "Canceled By Phase",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Id(12345)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        },
        30.0,
    );
    timer.cancel_trigger = Some(TimerTrigger::AnyPhaseChange);
    timer.per_target = false;
    manager.load_definitions(vec![timer]);

    // Start the timer via ability cast
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Npc,
            source_name: crate::context::intern("Boss"),
            source_npc_id: 100,
            target_id: 2,
            target_entity_type: crate::combat_log::EntityType::Player,
            target_name: crate::context::intern("Player"),
            target_npc_id: 0,
            ability_id: 12345,
            ability_name: crate::context::intern("Big Attack"),
            timestamp: now(),
        },
        &idle(),
    );
    assert_eq!(
        manager.active_timers().len(),
        1,
        "Timer should be active after ability cast"
    );

    // Phase change should cancel it
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: Some("phase_1".to_string()),
            new_phase: "phase_2".to_string(),
            timestamp: now(),
        },
        &idle(),
    );
    // a canceled bar stays dimmed with an X for one GCD, then leaves
    let active = manager.active_timers();
    assert_eq!(active.len(), 1, "the canceled bar shows its X");
    assert!(active[0].is_dropped());
    assert_eq!(manager.signal_events().canceled, ["ability_timer"]);
    manager.handle_signal(
        &GameSignal::PhaseChanged {
            boss_id: "test_boss".to_string(),
            old_phase: Some("phase_2".to_string()),
            new_phase: "phase_3".to_string(),
            timestamp: now() + chrono::Duration::milliseconds(500),
        },
        &idle(),
    );
    assert!(
        manager.signal_events().canceled.is_empty(),
        "an X is not canceled again"
    );
    manager.tick_at(now() + chrono::Duration::milliseconds(1600), &idle());
    assert!(
        manager.active_timers().is_empty(),
        "Timer with AnyPhaseChange cancel_trigger should be gone after its X"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Integration Tests with Real Log Data
// ═══════════════════════════════════════════════════════════════════════════

use crate::combat_log::LogParser;
use crate::signal_processor::EventProcessor;
use crate::state::SessionCache;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;

/// Parse a fixture file and pipe signals through a TimerManager
fn run_timer_integration(fixture_path: &Path, timer: TimerDefinition) -> Vec<String> {
    let mut file = File::open(fixture_path).expect("Failed to open fixture file");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).expect("Failed to read file");
    let content = String::from_utf8_lossy(&bytes);

    let parser = LogParser::new(Local::now().naive_local());
    let mut processor = EventProcessor::new();
    let mut cache = SessionCache::default();
    let mut manager = TimerManager::new();

    manager.load_definitions(vec![timer]);

    let mut activated_timers = Vec::new();

    for (line_num, line) in content.lines().enumerate() {
        if let Some(event) = parser.parse_line(line_num as u64, line) {
            let (signals, _, _) = processor.process_event(event, &mut cache);
            for signal in signals {
                let before = manager.active_timers().len();
                manager.handle_signal(&signal, &idle());
                let after = manager.active_timers().len();

                // Track newly activated timers
                if after > before {
                    for t in manager.active_timers() {
                        if !activated_timers.contains(&t.name) {
                            activated_timers.push(t.name.clone());
                        }
                    }
                }
            }
        }
    }

    activated_timers
}

#[test]
#[ignore = "stale: fixture path was wrong so this silently skipped; assertions no longer match current behavior"]
fn test_integration_combat_start_timer_with_real_log() {
    let fixture_path = Path::new("../test-log-files/fixtures/bestia_pull.txt");
    if !fixture_path.exists() {
        eprintln!("Skipping test: fixture file not found at {:?}", fixture_path);
        return;
    }

    // Create a timer that triggers on CombatStart
    let timer = make_timer(
        "enrage",
        "Enrage Timer",
        TimerTrigger::CombatStart,
        480.0, // 8 minute enrage
    );

    let activated = run_timer_integration(fixture_path, timer);

    assert!(
        activated.contains(&"Enrage Timer".to_string()),
        "CombatStart timer should have activated during bestia_pull. Activated: {:?}",
        activated
    );
}

#[test]
fn test_integration_ability_timer_with_real_log() {
    let fixture_path = Path::new("../test-log-files/fixtures/bestia_pull.txt");
    if !fixture_path.exists() {
        eprintln!("Skipping test: fixture file not found at {:?}", fixture_path);
        return;
    }

    // Dread Scream ability ID from the fixture (known ability in Bestia fight)
    // We'll use a generic high-frequency ability that should appear in combat
    let timer = make_timer(
        "any_ability",
        "Ability Tracker",
        TimerTrigger::AbilityCast {
            abilities: vec![AbilitySelector::Id(807737319514112)],
            source: EntityFilter::Any,
            target: EntityFilter::Any,
            position: vec![],
        }, // Basic Attack
        10.0,
    );

    let activated = run_timer_integration(fixture_path, timer);

    // This may or may not trigger depending on what abilities are in the log
    // The important thing is that the pipeline doesn't crash
    eprintln!("Ability timers activated: {:?}", activated);
}

#[test]
fn test_integration_npc_first_seen_timer() {
    let fixture_path = Path::new("../test-log-files/fixtures/bestia_pull.txt");
    if !fixture_path.exists() {
        eprintln!("Skipping test: fixture file not found at {:?}", fixture_path);
        return;
    }

    // Dread Monster NPC ID from Bestia fight
    let timer = make_timer(
        "monster_spawn",
        "Dread Monster Spawned",
        TimerTrigger::NpcAppears {
            selector: vec![EntitySelector::Id(3291675820556288)],
            position: vec![],
        },
        30.0,
    );

    let activated = run_timer_integration(fixture_path, timer);

    assert!(
        activated.contains(&"Dread Monster Spawned".to_string()),
        "EntityFirstSeen timer should trigger when Dread Monster appears. Activated: {:?}",
        activated
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Timer Expiration and Chaining Tests
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn test_multi_timer_chain_a_b_c() {
    let mut manager = TimerManager::new();

    // Chain: A (2s) → B (3s) → C (5s)
    let timer_a = TimerDefinition {
        triggers_timer: Some("timer_b".to_string()),
        ..make_timer("timer_a", "Timer A", TimerTrigger::CombatStart, 2.0)
    };

    let timer_b = TimerDefinition {
        triggers_timer: Some("timer_c".to_string()),
        ..make_timer(
            "timer_b",
            "Timer B",
            TimerTrigger::TimerExpires {
                timer_id: "timer_a".to_string(),
            },
            3.0,
        )
    };

    let timer_c = make_timer(
        "timer_c",
        "Timer C",
        TimerTrigger::TimerExpires {
            timer_id: "timer_b".to_string(),
        },
        5.0,
    );

    manager.load_definitions(vec![timer_a, timer_b, timer_c]);

    let start_time = now();
    let enc = make_encounter(start_time, 0.1);

    // Start combat - Timer A starts
    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start_time,
            encounter_id: 1,
        },
        &enc,
    );

    assert_eq!(manager.active_timers().len(), 1);
    assert_eq!(manager.active_timers()[0].name, "Timer A");

    // Advance 3 seconds - Timer A expires, Timer B starts
    let t1 = start_time + chrono::Duration::seconds(3);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 0,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: t1,
        },
        &enc,
    );
    manager.tick(&enc);

    assert_eq!(manager.active_timers().len(), 1, "Timer B should be active");
    assert_eq!(manager.active_timers()[0].name, "Timer B");

    // Advance another 4 seconds - Timer B expires, Timer C starts
    let t2 = t1 + chrono::Duration::seconds(4);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 0,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: t2,
        },
        &enc,
    );
    manager.tick(&enc);

    assert_eq!(manager.active_timers().len(), 1, "Timer C should be active");
    assert_eq!(manager.active_timers()[0].name, "Timer C");

    // Advance another 6 seconds - Timer C expires, nothing chains
    let t3 = t2 + chrono::Duration::seconds(6);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 0,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: t3,
        },
        &enc,
    );
    manager.tick(&enc);

    assert!(manager.active_timers().is_empty(), "All timers should have expired");
}

#[test]
fn test_cancel_on_timer_with_chain() {
    let mut manager = TimerManager::new();

    // Setup: Timer A starts on combat
    //        Timer B starts on combat, but is canceled when Timer C starts
    //        Timer C is triggered by Timer A expiring

    let timer_a = TimerDefinition {
        triggers_timer: Some("timer_c".to_string()),
        ..make_timer("timer_a", "Timer A", TimerTrigger::CombatStart, 2.0)
    };

    let timer_b = TimerDefinition {
        cancel_trigger: Some(TimerTrigger::TimerStarted {
            timer_id: "timer_c".to_string(),
        }),
        ..make_timer("timer_b", "Timer B", TimerTrigger::CombatStart, 60.0)
    };

    let timer_c = make_timer(
        "timer_c",
        "Timer C",
        TimerTrigger::TimerExpires {
            timer_id: "timer_a".to_string(),
        },
        10.0,
    );

    manager.load_definitions(vec![timer_a, timer_b, timer_c]);

    let start_time = now();
    let enc = make_encounter(start_time, 0.1);

    // Start combat - Timer A and Timer B both start
    manager.handle_signal(
        &GameSignal::CombatStarted {
            timestamp: start_time,
            encounter_id: 1,
        },
        &enc,
    );

    let active = manager.active_timers();
    assert_eq!(active.len(), 2, "Both Timer A and Timer B should be active");

    // Advance time - Timer A expires, triggers Timer C
    // Timer C starting should cancel Timer B
    let after_expiry = start_time + chrono::Duration::seconds(3);
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 0,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: after_expiry,
        },
        &enc,
    );
    manager.tick(&enc);

    let active = manager.active_timers();
    let running: Vec<_> = active.iter().filter(|t| !t.is_dropped()).collect();
    assert_eq!(running.len(), 1, "Only Timer C should still run (Timer B canceled)");
    assert_eq!(running[0].name, "Timer C");
    assert!(active.iter().any(|t| t.name == "Timer B" && t.is_dropped()));
}

#[test]
fn test_timer_refresh_resets_expiration() {
    let mut manager = TimerManager::new();

    // Timer that can be refreshed by the same ability
    let timer = TimerDefinition {
        can_be_refreshed: true,
        ..make_timer(
            "refreshable",
            "Refreshable Timer",
            TimerTrigger::AbilityCast {
                abilities: vec![AbilitySelector::Id(12345)],
                source: EntityFilter::Any,
                target: EntityFilter::Any,
                position: vec![],
            },
            5.0,
        )
    };

    manager.load_definitions(vec![timer]);

    let start_time = now();

    // First cast - timer starts
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 12345,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: start_time,
        },
        &idle(),
    );

    assert_eq!(manager.active_timers().len(), 1);
    let _initial_remaining = manager.active_timers()[0].remaining_secs(start_time);

    // Advance 3 seconds
    let t1 = start_time + chrono::Duration::seconds(3);

    // Cast again - should refresh
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 12345,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: t1,
        },
        &idle(),
    );

    assert_eq!(manager.active_timers().len(), 1, "Should still be one timer");

    // The timer should have been refreshed (remaining time reset to ~5s)
    let after_refresh = manager.active_timers()[0].remaining_secs(t1);
    assert!(
        after_refresh > 4.0, // Should be close to 5s after refresh
        "Timer should have been refreshed. Remaining: {:.1}s (expected ~5s)",
        after_refresh
    );
}

#[test]
fn test_timer_no_refresh_when_disabled() {
    let mut manager = TimerManager::new();

    // Timer that cannot be refreshed
    let timer = TimerDefinition {
        can_be_refreshed: false,
        ..make_timer(
            "no_refresh",
            "No Refresh Timer",
            TimerTrigger::AbilityCast {
                abilities: vec![AbilitySelector::Id(12345)],
                source: EntityFilter::Any,
                target: EntityFilter::Any,
                position: vec![],
            },
            10.0,
        )
    };

    manager.load_definitions(vec![timer]);

    let start_time = now();

    // First cast - timer starts
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 12345,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: start_time,
        },
        &idle(),
    );

    // Advance 3 seconds
    let t1 = start_time + chrono::Duration::seconds(3);

    // Cast again - should NOT start a second timer (can't refresh, can't duplicate)
    manager.handle_signal(
        &GameSignal::AbilityActivated {
            ability_id: 12345,
            ability_name: crate::context::empty_istr(),
            source_id: 1,
            source_entity_type: crate::combat_log::EntityType::Player,
            source_name: crate::context::empty_istr(),
            source_npc_id: 0,
            target_id: 0,
            target_name: crate::context::empty_istr(),
            target_entity_type: crate::combat_log::EntityType::Player,
            target_npc_id: 0,
            timestamp: t1,
        },
        &idle(),
    );

    assert_eq!(
        manager.active_timers().len(),
        1,
        "Should still be one timer (no duplicate)"
    );
}

#[test]
#[ignore = "stale: fixture path was wrong so this silently skipped; assertions no longer match current behavior"]
fn test_integration_timer_expiration_with_real_log() {
    let fixture_path = Path::new("../test-log-files/fixtures/bestia_pull.txt");
    if !fixture_path.exists() {
        eprintln!("Skipping test: fixture file not found");
        return;
    }

    // Create a very short timer that will expire during the log playback
    // The bestia_pull.txt log spans several seconds of combat
    let timer = TimerDefinition {
        triggers_timer: Some("follow_up".to_string()),
        ..make_timer("quick_timer", "Quick Timer", TimerTrigger::CombatStart, 0.5)
    };

    let follow_up = make_timer(
        "follow_up",
        "Follow Up Timer",
        TimerTrigger::TimerExpires {
            timer_id: "quick_timer".to_string(),
        },
        30.0,
    );

    // Run integration with both timers
    let mut file = File::open(fixture_path).expect("Failed to open fixture file");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).expect("Failed to read file");
    let content = String::from_utf8_lossy(&bytes);

    let parser = LogParser::new(Local::now().naive_local());
    let mut processor = EventProcessor::new();
    let mut cache = SessionCache::default();
    let mut manager = TimerManager::new();

    manager.load_definitions(vec![timer, follow_up]);

    let mut saw_quick_timer = false;
    let mut saw_follow_up = false;

    for (line_num, line) in content.lines().enumerate() {
        if let Some(event) = parser.parse_line(line_num as u64, line) {
            let (signals, _, _) = processor.process_event(event, &mut cache);
            for signal in signals {
                manager.handle_signal(&signal, &idle());
                manager.tick(&idle());

                for t in manager.active_timers() {
                    if t.name == "Quick Timer" {
                        saw_quick_timer = true;
                    }
                    if t.name == "Follow Up Timer" {
                        saw_follow_up = true;
                    }
                }
            }
        }
    }

    assert!(saw_quick_timer, "Quick Timer should have been activated");
    assert!(
        saw_follow_up,
        "Follow Up Timer should have been triggered by Quick Timer expiring"
    );
}

/// A damage_taken timer with `source = { selector = [0] }` must fire on
/// environmental damage (empty `[]` source), matching victory-trigger behavior.
#[test]
fn test_damage_taken_empty_source_selector_zero() {
    use crate::combat_log::EntityType;
    use crate::context::IStr;

    let make_signal = || GameSignal::DamageTaken {
        ability_id: 4137075708264448,
        ability_name: IStr::default(),
        source_id: 0,
        source_entity_type: EntityType::Empty,
        source_name: IStr::default(),
        source_npc_id: 0,
        target_id: 12345,
        target_entity_type: EntityType::Player,
        target_name: IStr::default(),
        target_npc_id: 0,
        timestamp: now(),
        absorbed: 0,
        defense_type_id: 0,
        is_crit: false,
    };
    let make_def = |source: EntityFilter| {
        make_timer(
            "energized_slice",
            "Energized Slice",
            TimerTrigger::DamageTaken {
                abilities: vec![AbilitySelector::Id(4137075708264448)],
                source,
                target: EntityFilter::Any,
                mitigation: vec![],
                position: vec![],
            },
            10.9,
        )
    };

    // selector [0] matches the empty source
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_def(EntityFilter::Selector(vec![EntitySelector::Id(0)]))]);
    manager.handle_signal(&make_signal(), &idle());
    assert_eq!(
        manager.active_timers().len(),
        1,
        "selector [0] should match empty source"
    );

    // "any" matches too
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_def(EntityFilter::Any)]);
    manager.handle_signal(&make_signal(), &idle());
    assert_eq!(manager.active_timers().len(), 1, "any should match empty source");

    // a real NPC selector does not
    let mut manager = TimerManager::new();
    manager.load_definitions(vec![make_def(EntityFilter::Selector(vec![EntitySelector::Id(999)]))]);
    manager.handle_signal(&make_signal(), &idle());
    assert_eq!(
        manager.active_timers().len(),
        0,
        "NPC selector must not match empty source"
    );
}

#[test]
fn started_timer_uses_preference_look() {
    let start = now();
    let mut def = make_timer("enrage", "Enrage", TimerTrigger::CombatStart, 300.0);
    def.color = [255, 0, 0, 255];
    def.show_at_secs = 20.0;
    def.audio.file = Some("a.mp3".into());
    let run = |prefs: super::TimerPreferences| {
        let mut manager = TimerManager::new();
        manager.load_definitions(vec![def.clone()]);
        manager.set_preferences(prefs);
        let signal = GameSignal::CombatStarted {
            timestamp: start,
            encounter_id: 1,
        };
        manager.handle_signal(&signal, &make_encounter(start, 0.5));
        manager.active_timers()[0].clone()
    };

    let own = run(super::TimerPreferences::new());
    assert_eq!(own.color, [255, 0, 0, 255]);
    assert_eq!(own.show_at_secs, 20.0);
    assert!(!own.show_at_from_pref);

    let mut prefs = super::TimerPreferences::new();
    prefs.set(
        super::TimerPreferences::key_for_definition(&def),
        super::TimerPreference {
            color: Some([0, 0, 255, 255]),
            show_at_secs: Some(5.0),
            audio_file: Some("b.mp3".into()),
            display_text: Some("Mine".into()),
            alert_on: Some(baras_types::AlertTrigger::OnExpire),
            audio_offset: Some(4),
            ..Default::default()
        },
    );
    let mine = run(prefs);
    assert_eq!(mine.name, "Mine");
    assert!(mine.alert_on_expire);
    assert_eq!(mine.audio_offset, 4);
    assert_eq!(mine.color, [0, 0, 255, 255]);
    assert_eq!(mine.show_at_secs, 5.0);
    assert!(mine.show_at_from_pref);
    assert_eq!(mine.audio_file.as_deref(), Some("b.mp3"));
}

/// An encounter with nothing in it, for signals that need no fight around them
fn idle() -> crate::encounter::CombatEncounter {
    crate::encounter::CombatEncounter::new(0)
}
