//! Timers with `wait_for_ability` inside TimerManager, driven by hand-built signals.

use std::sync::Arc;

use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::json;

use super::{AreaModels, Forecast, ReactiveTracker};
use crate::combat_log::EntityType;
use crate::context::empty_istr;
use crate::dsl::{BossEncounterDefinition, BossTimerDefinition, LoadedBoss};
use crate::encounter::{CombatEncounter, EncounterState, ProcessingMode};
use crate::signal_processor::{GameSignal, SignalHandler};
use crate::timers::{TimerDefinition, TimerManager};

const NPC: i64 = 500;
pub(super) const A: i64 = 1;
pub(super) const H: i64 = 2;

pub(super) fn t0() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 1, 1)
        .unwrap()
        .and_hms_opt(20, 0, 0)
        .unwrap()
}

pub(super) fn at(secs: f64) -> NaiveDateTime {
    t0() + Duration::milliseconds((secs * 1000.0) as i64)
}

pub(super) fn models(a_extra: serde_json::Value, rules: serde_json::Value) -> AreaModels {
    let mut a = json!({"id": A, "prio": 50, "cd": 30.0, "lockout": 1.5});
    for (k, v) in a_extra.as_object().unwrap() {
        a[k] = v.clone();
    }
    let npc = json!({"abilities": [a, {"id": H, "prio": 90, "cd": 30.0, "lockout": 3.0}], "rules": rules});
    [(NPC, Arc::new(serde_json::from_value(npc).unwrap()))]
        .into_iter()
        .collect()
}

/// A manager with one 30s timer started by a cast of A that waits for A
pub(super) fn manager(models: AreaModels) -> TimerManager {
    let timer: TimerDefinition = toml::from_str(
        r#"
id = "t_a"
name = "A"
trigger = { type = "ability_cast", abilities = [1] }
duration_secs = 30.0
can_be_refreshed = true
wait_for_ability = [1]
"#,
    )
    .unwrap();
    let mut manager = TimerManager::new().without_game_time_interpolation();
    manager.load_definitions(vec![timer]);
    manager.reactive = ReactiveTracker::new(models, [A].into_iter().collect(), false);
    manager
}

pub(super) fn encounter(id: u64, state: EncounterState, start: Option<NaiveDateTime>) -> CombatEncounter {
    let mut enc = CombatEncounter::new(id, ProcessingMode::Live);
    enc.enter_combat_time = start;
    enc.state = state;
    enc
}

pub(super) fn cast(ability: i64, entity: i64, secs: f64) -> GameSignal {
    GameSignal::AbilityActivated {
        ability_id: ability,
        ability_name: empty_istr(),
        source_id: entity,
        source_entity_type: EntityType::Npc,
        source_name: empty_istr(),
        source_npc_id: NPC,
        target_id: 0,
        target_name: empty_istr(),
        target_entity_type: EntityType::Player,
        target_npc_id: 0,
        timestamp: at(secs),
    }
}

fn end_of(manager: &TimerManager) -> Option<NaiveDateTime> {
    manager.active_timers().first().map(|t| t.expires_at)
}

#[test]
fn timer_end_follows_the_model() {
    let mut m = manager(models(json!({}), json!([])));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(33.0))); // 30s cooldown, then the higher-priority H takes 3s
    m.handle_signal(&cast(9, 7, 20.0), Some(&enc)); // not in the model: changes nothing this far out
    assert_eq!(end_of(&m), Some(at(33.0)));
}

#[test]
fn awaited_cast_restarts_the_timer_on_the_new_prediction() {
    let mut m = manager(models(json!({}), json!([])));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    // the same timer, restarted by the cast it waited for, now counts to the next one
    m.handle_signal(&cast(A, 7, 31.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(64.0))); // 31 + 30, then H (never cast, so due) takes its 3s
}

#[test]
fn other_triggers_do_not_restart_a_running_timer() {
    let mut m = manager(models(json!({}), json!([])));
    let mut timer = m.definitions.get("t_a").unwrap().as_ref().clone();
    timer.trigger = toml::from_str::<TimerDefinition>(
        "id = \"x\"\nname = \"X\"\ntrigger = { type = \"ability_cast\", abilities = [1, 9] }\nduration_secs = 1.0",
    )
    .unwrap()
    .trigger;
    m.load_definitions(vec![timer]);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    let started = |m: &TimerManager| m.active_timers().first().map(|t| t.started_at);
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(9, 7, 20.0), Some(&enc)); // a filler that also triggers the timer
    assert_eq!((started(&m), end_of(&m)), (Some(at(0.0)), Some(at(33.0))));
    m.handle_signal(&cast(A, 7, 33.0), Some(&enc)); // the awaited cast: a fresh bar to the next one
    assert_eq!((started(&m), end_of(&m)), (Some(at(33.0)), Some(at(66.0))));
}

#[test]
fn not_possible_cancels() {
    let rules = json!([{"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 3}]}]);
    let mut m = manager(models(json!({"stages": [1]}), rules));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert!(end_of(&m).is_some());
    m.handle_signal(&cast(H, 7, 5.0), Some(&enc));
    assert!(m.active_timers().iter().all(|t| t.is_dropped()), "shows its X");
    assert!(m.canceled_timer_ids().iter().any(|id| id == "t_a"));
}

#[test]
fn model_removals_are_kept_only_when_recording() {
    let rules = json!([{"on": {"kind": "cast", "ability": H}, "steps": [{"stage": 3}]}]);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    for record in [false, true] {
        let mut m = manager(models(json!({"stages": [1]}), rules.clone()));
        if record {
            m = m.with_model_removals();
        }
        m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
        m.handle_signal(&cast(H, 7, 5.0), Some(&enc));
        let expected: Vec<String> = if record { vec!["t_a".into()] } else { Vec::new() };
        assert_eq!(m.take_model_removals(), expected);
        assert!(m.take_model_removals().is_empty());
    }
}

#[test]
fn timer_runs_static_without_a_model_for_the_npc() {
    let mut m = manager(models(json!({}), json!([])));
    m.reactive = None; // unreadable or missing model file
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(30.0)));
}

#[test]
fn events_between_pulls_do_not_feed_the_model() {
    let mut m = manager(models(json!({}), json!([])));
    let pull1 = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&pull1));
    m.handle_signal(
        &GameSignal::CombatEnded {
            timestamp: at(50.0),
            encounter_id: 1,
            success: false,
        },
        Some(&pull1),
    );
    // the raid waits: the boss casts H while the next encounter has not started
    let waiting = encounter(2, EncounterState::NotStarted, None);
    m.handle_signal(&cast(H, 7, 99.0), Some(&waiting));
    assert_eq!(m.reactive.as_ref().unwrap().instance_count(), 0);
    let pull2 = encounter(2, EncounterState::InCombat, Some(at(100.0)));
    m.handle_signal(&cast(A, 7, 100.0), Some(&pull2));
    assert_eq!(m.reactive.as_ref().unwrap().instance_count(), 1);
    assert_eq!(end_of(&m), Some(at(133.0)));
}

#[test]
fn each_instance_has_its_own_model() {
    let mut tracker = ReactiveTracker::new(models(json!({}), json!([])), [A].into_iter().collect(), false).unwrap();
    tracker.observe(&cast(A, 7, 0.0), Some(t0()), false);
    tracker.observe(&cast(A, 8, 10.0), Some(t0()), false); // a second NPC of the same class
    // entity 7: 30 + H's 3s. One shared model would say 43.
    assert_eq!(tracker.forecast(&[A as u64], at(10.0)), Forecast::At(at(33.0)));
}

#[test]
fn no_dynamic_timers_means_no_tracker() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("definitions/encounters/operations");
    let mut boss = BossEncounterDefinition {
        id: "b".into(),
        name: "B".into(),
        ..Default::default()
    };
    let loaded = |boss: &BossEncounterDefinition, model: &str| {
        vec![LoadedBoss::new(boss.clone()).with_model_path(Some(dir.join(model)))]
    };
    let timer = |extra: &str| -> BossTimerDefinition {
        toml::from_str(&format!(
            "id = \"t_a\"\nname = \"A\"\ntrigger = {{ type = \"combat_start\" }}\nduration_secs = 30.0\n{extra}"
        ))
        .unwrap()
    };
    boss.timers = vec![timer("")];
    let mut m = TimerManager::new();
    m.load_boss_definitions(loaded(&boss, "eternity_vault.model.json"));
    assert!(m.reactive.is_none());

    boss.timers = vec![timer("wait_for_ability = [2508436994523136]")];
    boss.name = "B1".into(); // new fingerprint
    m.load_boss_definitions(loaded(&boss, "eternity_vault.model.json"));
    assert!(m.reactive.is_some());

    boss.name = "B2".into(); // new fingerprint
    m.load_boss_definitions(loaded(&boss, "no_such.model.json"));
    assert!(m.reactive.is_none());
}

fn effect_on(entity: i64, effect: i64, secs: f64) -> GameSignal {
    GameSignal::EffectApplied {
        effect_id: effect,
        effect_name: empty_istr(),
        action_id: effect,
        action_name: empty_istr(),
        source_id: 1,
        source_name: empty_istr(),
        source_entity_type: EntityType::Player,
        source_npc_id: 0,
        target_id: entity,
        target_name: empty_istr(),
        target_entity_type: EntityType::Npc,
        target_npc_id: NPC,
        timestamp: at(secs),
        charges: None,
    }
}

#[test]
fn only_effects_the_model_uses_report_a_change() {
    let mut npc =
        json!({"abilities": [{"id": A, "prio": 50, "cd": 30.0}], "tag_effects": [{"effect": 77, "tags": ["m"]}]});
    npc["rules"] = json!([]);
    let models: AreaModels = [(NPC, Arc::new(serde_json::from_value(npc).unwrap()))]
        .into_iter()
        .collect();
    let mut tracker = ReactiveTracker::new(models, [A].into_iter().collect(), false).unwrap();
    assert!(tracker.observe(&effect_on(7, 4242, 0.5), Some(t0()), false)); // first line: the model is created
    assert!(tracker.observe(&cast(A, 7, 1.0), Some(t0()), false));
    // a player's debuff on the boss: nothing the model follows
    assert!(!tracker.observe(&effect_on(7, 4242, 2.0), Some(t0()), false));
    assert!(tracker.observe(&effect_on(7, 77, 3.0), Some(t0()), false)); // the boss's own mode
}

#[test]
fn a_bar_started_on_a_signal_the_model_ignores_still_gets_its_forecast() {
    // Revan's first log line came after combat start: his model starts, then the combat-start
    // bar opens on a signal that changes nothing in the model
    let mut m = manager(models(json!({}), json!([])));
    let mut timer = m.definitions.get("t_a").unwrap().as_ref().clone();
    timer.trigger = toml::from_str::<TimerDefinition>(
        "id = \"x\"\nname = \"X\"\ntrigger = { type = \"ability_cast\", abilities = [9] }\nduration_secs = 1.0",
    )
    .unwrap()
    .trigger;
    m.load_definitions(vec![timer]);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&effect_on(7, 4242, 0.5), Some(&enc)); // the model starts
    let mut other = cast(9, 8, 0.6);
    if let GameSignal::AbilityActivated { source_npc_id, .. } = &mut other {
        *source_npc_id = 999; // an NPC without a model
    }
    m.handle_signal(&other, Some(&enc));
    assert_eq!(end_of(&m), Some(at(3.6))); // A is ready, the never-cast H goes first for its 3s
}

#[test]
fn a_first_forecast_never_cancels_a_bar_the_model_has_not_caught_up_with() {
    // a floor's bar opens on its phase before the boss's model sees the new stage: it keeps its time
    let mut m = manager(models(json!({"stages": [3]}), json!([])));
    let mut timer = m.definitions.get("t_a").unwrap().as_ref().clone();
    timer.trigger = toml::from_str::<TimerDefinition>(
        "id = \"x\"\nname = \"X\"\ntrigger = { type = \"ability_cast\", abilities = [9] }\nduration_secs = 1.0",
    )
    .unwrap()
    .trigger;
    m.load_definitions(vec![timer]);
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&effect_on(7, 4242, 0.5), Some(&enc)); // the model starts, stage 1: A not possible
    let mut other = cast(9, 8, 0.6);
    if let GameSignal::AbilityActivated { source_npc_id, .. } = &mut other {
        *source_npc_id = 999;
    }
    m.handle_signal(&other, Some(&enc));
    assert_eq!(end_of(&m), Some(at(30.6)));
}

#[test]
fn dynamic_timers_off_runs_model_timers_fixed() {
    // the opt-out: no model, no smoothing, the authored duration
    let mut m = manager(models(json!({}), json!([])));
    m.set_display(baras_types::TimerDisplay {
        dynamic_timers: false,
        smooth_model_bars: false,
        ..Default::default()
    });
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(30.0)));
    m.handle_signal(&cast(H, 7, 29.0), Some(&enc)); // would push the model's answer
    assert_eq!(end_of(&m), Some(at(30.0)));
    assert!(m.active_timers().first().is_some_and(|t| t.shown.is_none()));
}

#[test]
fn a_restarted_bar_runs_its_own_duration_not_the_last_forecast() {
    let mut m = manager(models(json!({}), json!([])));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(H, 7, 0.0), Some(&enc));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(33.0))); // the model moved the 30s bar to 33s
    // without the model the restart is a plain refresh: the authored 30s
    m.set_display(baras_types::TimerDisplay {
        dynamic_timers: false,
        smooth_model_bars: false,
        ..Default::default()
    });
    m.handle_signal(&cast(A, 7, 31.0), Some(&enc));
    assert_eq!(end_of(&m), Some(at(61.0)));
}

#[test]
fn a_cast_from_an_npc_the_model_does_not_know_restarts_the_bar_like_a_fixed_timer() {
    let mut m = manager(models(json!({}), json!([])));
    let enc = encounter(1, EncounterState::InCombat, Some(t0()));
    m.handle_signal(&cast(A, 7, 0.0), Some(&enc));
    let unknown_caster = |secs| match cast(A, 8, secs) {
        GameSignal::AbilityActivated {
            timestamp, ability_id, ..
        } => GameSignal::AbilityActivated {
            ability_id,
            ability_name: empty_istr(),
            source_id: 8,
            source_entity_type: EntityType::Npc,
            source_name: empty_istr(),
            source_npc_id: 999, // another difficulty's id, missing from the model
            target_id: 0,
            target_name: empty_istr(),
            target_entity_type: EntityType::Player,
            target_npc_id: 0,
            timestamp,
        },
        _ => unreachable!(),
    };
    m.handle_signal(&unknown_caster(10.0), Some(&enc));
    assert_eq!(m.active_timers().first().map(|t| t.started_at), Some(at(10.0)));
    assert_eq!(end_of(&m), Some(at(40.0)));
}

#[test]
fn an_npc_started_by_deaths_runs_its_clocks_from_the_last_one() {
    // Ruugar: the script sets him on the raid when the last bridge crew dies, before players see him
    let npc = json!({
        "abilities": [{"id": A, "prio": 50, "cd": 30.0, "lockout": 1.5,
                       "tags": {"requires": [], "blocked": [{"tag": "d", "on": "caster", "count": 1}]}}],
        "tag_effects": [{"effect": 9, "tags": ["d"], "duration": 15.0, "at_start": true}],
        "start_after": [70, 71],
    });
    let models: AreaModels = [(NPC, Arc::new(serde_json::from_value(npc).unwrap()))]
        .into_iter()
        .collect();
    let mut tracker = ReactiveTracker::new(models, [A].into_iter().collect(), false).unwrap();
    let death = |npc_id: i64, secs: f64| GameSignal::EntityDeath {
        entity_id: npc_id * 10,
        entity_type: EntityType::Npc,
        npc_id,
        entity_name: String::new(),
        killer_id: 0,
        timestamp: at(secs),
    };
    tracker.observe(&death(70, 196.0), Some(t0()), false);
    tracker.observe(&death(71, 198.5), Some(t0()), false);
    let seen = GameSignal::NpcFirstSeen {
        entity_id: 7,
        npc_id: NPC,
        entity_name: String::new(),
        timestamp: at(200.0),
    };
    tracker.observe(&seen, Some(t0()), false);
    assert_eq!(tracker.forecast(&[A as u64], at(200.0)), Forecast::At(at(213.5)));
}

#[test]
fn an_npc_joining_late_starts_its_clocks_when_first_seen() {
    // Ruugar joins minutes into the pull: his 15s opening delay runs from his first line
    let npc = json!({
        "abilities": [{"id": A, "prio": 50, "cd": 30.0, "lockout": 1.5,
                       "tags": {"requires": [], "blocked": [{"tag": "d", "on": "caster", "count": 1}]}}],
        "tag_effects": [{"effect": 9, "tags": ["d"], "duration": 15.0, "at_start": true}],
    });
    let models: AreaModels = [(NPC, Arc::new(serde_json::from_value(npc).unwrap()))]
        .into_iter()
        .collect();
    let mut tracker = ReactiveTracker::new(models, [A].into_iter().collect(), false).unwrap();
    let seen = GameSignal::NpcFirstSeen {
        entity_id: 7,
        npc_id: NPC,
        entity_name: String::new(),
        timestamp: at(200.0),
    };
    assert!(tracker.observe(&seen, Some(t0()), false));
    assert_eq!(tracker.forecast(&[A as u64], at(200.0)), Forecast::At(at(215.0)));
}
