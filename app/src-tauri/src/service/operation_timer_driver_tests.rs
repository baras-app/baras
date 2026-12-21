//! Which signals drive the operation timer, and when

use super::{OperationTimerDriver, Transition};
use baras_core::boss::LoadedBoss;
use baras_core::encounter::CombatEncounter;
use baras_core::{BossEncounterDefinition, GameSignal};
use baras_types::InstanceKind::{self, Flashpoint, OpenWorld, Operation};
use chrono::NaiveDateTime;
use std::sync::Arc;

fn at() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("2026-12-20T20:00:00", "%Y-%m-%dT%H:%M:%S").unwrap()
}

/// An encounter whose definition 0 is a regular boss and 1 the final one
fn encounter() -> CombatEncounter {
    let boss = |is_final_boss| {
        LoadedBoss::new(BossEncounterDefinition {
            area_name: "Operation".to_string(),
            area_id: 1,
            is_final_boss,
            ..Default::default()
        })
    };
    let mut enc = CombatEncounter::new(0);
    enc.ident.load_boss_definitions(Arc::new(vec![boss(false), boss(true)]));
    enc
}

fn detected(definition_idx: usize) -> GameSignal {
    GameSignal::BossEncounterDetected {
        definition_id: String::new(),
        boss_name: String::new(),
        definition_idx,
        entity_id: 0,
        npc_id: 0,
        boss_npc_class_ids: Vec::new(),
        timestamp: at(),
    }
}

fn ended(success: bool) -> GameSignal {
    // Detected after the combat-exit grace; the kill was earlier
    GameSignal::CombatEnded {
        timestamp: at() + chrono::Duration::seconds(15),
        end_time: at(),
        encounter_id: 0,
        success,
    }
}

fn entered(area_id: i64) -> GameSignal {
    GameSignal::AreaEntered {
        area_id,
        area_name: "Logged".to_string(),
        difficulty_id: 2,
        difficulty_name: String::new(),
        timestamp: at(),
    }
}

fn forward(d: &mut OperationTimerDriver, signal: &GameSignal, kind: InstanceKind) -> Option<Transition> {
    d.forward(signal, &encounter(), kind, kind, true)
}

fn final_kill(kind: InstanceKind) -> Option<Transition> {
    Some(Transition::FinalKill { kind, ended_at: at() })
}

#[test]
fn first_boss_pull_starts_only_in_an_operation() {
    let mut d = OperationTimerDriver::default();
    assert_eq!(forward(&mut d, &detected(0), Operation), Some(Transition::AutoStart));
    assert_eq!(forward(&mut d, &detected(0), Flashpoint), None);
    assert_eq!(forward(&mut d, &detected(0), OpenWorld), None);
}

#[test]
fn start_region_starts_anywhere() {
    let mut d = OperationTimerDriver::default();
    let crossed = GameSignal::OperationTimerStart {
        entity_id: 1,
        timestamp: at(),
    };
    assert_eq!(forward(&mut d, &crossed, OpenWorld), Some(Transition::AutoStart));
}

#[test]
fn final_boss_kill_stops_and_a_wipe_keeps_running() {
    let mut d = OperationTimerDriver::default();
    forward(&mut d, &detected(1), Operation);
    assert_eq!(forward(&mut d, &ended(false), Operation), None, "wipe");
    assert_eq!(
        forward(&mut d, &ended(true), OpenWorld),
        final_kill(Operation),
        "kill after the wipe, its end signalled with the zone-out"
    );
    assert_eq!(
        forward(&mut d, &ended(true), Operation),
        None,
        "the next fight is not the final boss"
    );
}

#[test]
fn other_boss_kill_does_not_stop() {
    let mut d = OperationTimerDriver::default();
    forward(&mut d, &detected(0), Operation);
    assert_eq!(forward(&mut d, &ended(true), Operation), None);
}

#[test]
fn area_entry_forwards_only_a_kind_change_with_the_defined_name() {
    let mut d = OperationTimerDriver::default();
    let enc = encounter();
    assert_eq!(d.forward(&entered(1), &enc, Operation, Operation, true), None);
    assert_eq!(
        d.forward(&entered(1), &enc, OpenWorld, Operation, true),
        Some(Transition::AreaKindChanged {
            prev: OpenWorld,
            new: Operation,
            area_id: 1,
            difficulty_id: 2,
            name: "Operation".to_string(),
        })
    );
    let Some(Transition::AreaKindChanged { name, .. }) = d.forward(&entered(7), &enc, OpenWorld, Operation, true)
    else {
        panic!("no transition");
    };
    assert_eq!(name, "Logged", "an area without definitions keeps its logged name");
}

#[test]
fn instance_reset_forwards_the_run_start() {
    let mut d = OperationTimerDriver::default();
    let reset = GameSignal::InstanceReset {
        run_started: Some(at()),
        timestamp: at(),
    };
    assert_eq!(
        forward(&mut d, &reset, Operation),
        Some(Transition::InstanceReset {
            kind: Operation,
            run_started: Some(at()),
        })
    );
}

#[test]
fn historical_signals_never_drive_the_clock() {
    let mut d = OperationTimerDriver::default();
    let enc = encounter();
    assert_eq!(d.forward(&detected(1), &enc, Operation, Operation, false), None);
    assert_eq!(d.forward(&entered(1), &enc, OpenWorld, Operation, false), None);
    // The final boss snapshot is still taken
    assert_eq!(
        d.forward(&ended(true), &enc, Operation, Operation, true),
        final_kill(Operation)
    );
}
