//! Operation timer rules, scenario by scenario, with a test clock

use super::{Now, OperationTimerState};
use baras_types::InstanceKind::{self, Flashpoint, OpenWorld, Operation, Pvp};
use chrono::NaiveDateTime;
use std::time::{Duration, Instant};

const OP: i64 = 100;
const OTHER_OP: i64 = 200;
const FP: i64 = 300;
const WARZONE: i64 = 400;
const HM: i64 = 2;
const SM: i64 = 1;
const VETERAN: i64 = 4;

/// A test clock: `at(s)` is `s` seconds after a fixed start, on both clocks
struct Clock {
    instant: Instant,
    wall: NaiveDateTime,
}

impl Clock {
    fn new() -> Self {
        Self {
            instant: Instant::now(),
            wall: NaiveDateTime::parse_from_str("2026-12-20T20:00:00", "%Y-%m-%dT%H:%M:%S").unwrap(),
        }
    }

    fn at(&self, secs: u64) -> Now {
        Now {
            instant: self.instant + Duration::from_secs(secs),
            wall: self.wall + chrono::Duration::seconds(secs as i64),
        }
    }

    fn wall(&self, secs: u64) -> NaiveDateTime {
        self.at(secs).wall
    }
}

fn kind_change(t: &mut OperationTimerState, prev: InstanceKind, new: InstanceKind, area: (i64, i64), now: Now) -> bool {
    t.on_area_kind_changed(prev, new, area.0, area.1, "Area".to_string(), now)
}

/// Zone into an instance from the open world (the game logs the entry without, then with,
/// its difficulty: only the second changes the kind)
fn enter(t: &mut OperationTimerState, kind: InstanceKind, area: (i64, i64), now: Now) -> bool {
    kind_change(t, OpenWorld, kind, area, now)
}

fn leave(t: &mut OperationTimerState, kind: InstanceKind, now: Now) -> bool {
    kind_change(t, kind, OpenWorld, (0, 0), now)
}

/// In an operation with the clock started by its start region at `start`
fn running_op(c: &Clock, start: u64) -> OperationTimerState {
    let mut t = OperationTimerState::default();
    enter(&mut t, Operation, (OP, HM), c.at(0));
    t.auto_start(c.at(start));
    t
}

// ═══════════════════════════════════════════════════════════════════════════
// Operations: start
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn op_entry_does_not_start() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    enter(&mut t, Operation, (OP, HM), c.at(0));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(60)), 0);
}

#[test]
fn op_start_region_or_first_pull_starts_from_zero() {
    let c = Clock::new();
    let t = running_op(&c, 10);
    assert!(t.is_running());
    assert_eq!(t.elapsed_secs(c.at(70)), 60);
}

#[test]
fn op_auto_start_drops_time_kept_from_the_previous_run() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.on_final_kill(Operation, c.wall(500), c.at(500));
    assert_eq!(t.elapsed_secs(c.at(600)), 500);
    leave(&mut t, Operation, c.at(600));
    enter(&mut t, Operation, (OTHER_OP, HM), c.at(700));
    assert!(t.auto_start(c.at(800)));
    assert_eq!(t.elapsed_secs(c.at(810)), 10);
}

#[test]
fn op_later_crossing_or_pull_does_not_restart() {
    let c = Clock::new();
    let mut t = running_op(&c, 10);
    assert!(!t.auto_start(c.at(300)));
    assert_eq!(t.elapsed_secs(c.at(310)), 300);
}

// ═══════════════════════════════════════════════════════════════════════════
// Operations: stop
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn op_final_kill_stops_at_the_kill_not_the_signal() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    // The kill at 1000 is signalled 3 s later, after the combat-exit grace window
    assert!(t.on_final_kill(Operation, c.wall(1000), c.at(1003)));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(2000)), 1000);
}

#[test]
fn final_kill_outside_an_operation_or_flashpoint_changes_nothing() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    assert!(!t.on_final_kill(OpenWorld, c.wall(100), c.at(100)));
    assert!(!t.on_final_kill(Pvp, c.wall(100), c.at(100)));
    assert!(t.is_running());
}

// ═══════════════════════════════════════════════════════════════════════════
// Leaving an operation
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn op_back_within_the_timeout_keeps_running() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    leave(&mut t, Operation, c.at(100));
    assert!(t.tick(c.at(699)));
    enter(&mut t, Operation, (OP, HM), c.at(699));
    assert!(t.tick(c.at(800)));
    assert!(t.is_running());
    // Time outside counts: the run went on
    assert_eq!(t.elapsed_secs(c.at(800)), 800);
}

#[test]
fn op_away_past_the_timeout_stops_at_the_exit() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    leave(&mut t, Operation, c.at(100));
    assert!(t.tick(c.at(699)));
    assert!(t.tick(c.at(700)), "the stop ticks");
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(900)), 100);
    assert!(!t.tick(c.at(901)), "a stopped clock does not tick");
}

#[test]
fn op_timeout_stop_still_allows_the_next_auto_start() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    leave(&mut t, Operation, c.at(100));
    t.tick(c.at(700));
    enter(&mut t, Operation, (OTHER_OP, HM), c.at(800));
    assert!(t.auto_start(c.at(900)));
}

// ═══════════════════════════════════════════════════════════════════════════
// Instances
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn joining_another_operation_stops() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    leave(&mut t, Operation, c.at(100));
    assert!(enter(&mut t, Operation, (OTHER_OP, HM), c.at(200)));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(300)), 200);
}

#[test]
fn same_operation_other_difficulty_stops() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    leave(&mut t, Operation, c.at(100));
    assert!(enter(&mut t, Operation, (OP, SM), c.at(200)));
    assert!(!t.is_running());
}

#[test]
fn instance_reset_restarts_from_the_new_run_start() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    assert!(t.on_instance_reset(Operation, Some(c.wall(900)), c.at(960)));
    assert!(t.is_running());
    assert_eq!(t.elapsed_secs(c.at(1000)), 100);
}

#[test]
fn instance_reset_before_the_new_start_zeroes() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    assert!(t.on_instance_reset(Operation, None, c.at(960)));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(1000)), 0);
    assert!(
        t.auto_start(c.at(1000)),
        "the new run's start region or first pull starts it"
    );
}

#[test]
fn instance_reset_leaves_a_stopped_clock_alone() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.on_final_kill(Operation, c.wall(500), c.at(500));
    assert!(!t.on_instance_reset(Operation, Some(c.wall(900)), c.at(960)));
    assert_eq!(t.elapsed_secs(c.at(1000)), 500);
}

// ═══════════════════════════════════════════════════════════════════════════
// Manual controls
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn manual_stop_blocks_region_and_pull() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    assert!(t.manual_stop(c.at(100)));
    assert!(!t.auto_start(c.at(200)));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(300)), 100);
}

#[test]
fn manual_pause_survives_same_instance_reentry() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.manual_stop(c.at(100));
    leave(&mut t, Operation, c.at(200));
    enter(&mut t, Operation, (OP, HM), c.at(300));
    assert!(!t.auto_start(c.at(400)));
}

#[test]
fn manual_pause_in_a_different_operation() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.manual_stop(c.at(100));
    leave(&mut t, Operation, c.at(200));
    enter(&mut t, Operation, (OTHER_OP, HM), c.at(300));
    assert!(!t.auto_start(c.at(400)), "the pause still blocks the start");
}

#[test]
fn manual_pause_entering_a_flashpoint() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.manual_stop(c.at(100));
    leave(&mut t, Operation, c.at(200));
    enter(&mut t, Flashpoint, (FP, VETERAN), c.at(300));
    assert!(t.is_running(), "flashpoint entry zeroes and starts");
    assert_eq!(t.elapsed_secs(c.at(310)), 10);
}

#[test]
fn manual_pause_reentering_the_same_flashpoint() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    enter(&mut t, Flashpoint, (FP, VETERAN), c.at(0));
    t.manual_stop(c.at(100));
    leave(&mut t, Flashpoint, c.at(200));
    enter(&mut t, Flashpoint, (FP, VETERAN), c.at(300));
    assert!(t.is_running(), "flashpoint entry zeroes and starts");
    assert_eq!(t.elapsed_secs(c.at(310)), 10);
}

#[test]
fn manual_start_and_reset() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    assert!(t.manual_start(c.at(0)));
    t.manual_stop(c.at(50));
    assert!(t.manual_start(c.at(100)), "start resumes a pause");
    assert_eq!(t.elapsed_secs(c.at(150)), 100);
    assert!(t.reset());
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(200)), 0);
    assert!(t.auto_start(c.at(200)), "reset lifts the pause");
}

#[test]
fn manual_start_still_stops_on_final_kill() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    enter(&mut t, Operation, (OP, HM), c.at(0));
    t.manual_start(c.at(0));
    t.on_final_kill(Operation, c.wall(500), c.at(503));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(600)), 500);
}

#[test]
fn manual_start_and_instance_reset() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    enter(&mut t, Operation, (OP, HM), c.at(0));
    t.manual_start(c.at(0));
    assert!(!t.on_instance_reset(Operation, Some(c.wall(900)), c.at(960)));
    assert_eq!(
        t.elapsed_secs(c.at(1000)),
        1000,
        "the manually started clock keeps going"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Flashpoints and PvP
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn flashpoint_and_warzone_entry_zero_and_start() {
    let c = Clock::new();
    for (kind, area) in [(Flashpoint, (FP, VETERAN)), (Pvp, (WARZONE, 0))] {
        let mut t = running_op(&c, 0);
        t.on_final_kill(Operation, c.wall(500), c.at(500));
        leave(&mut t, Operation, c.at(600));
        assert!(enter(&mut t, kind, area, c.at(700)));
        assert!(t.is_running());
        assert_eq!(t.elapsed_secs(c.at(710)), 10);
    }
}

#[test]
fn flashpoint_and_warzone_leaving_stops() {
    let c = Clock::new();
    for (kind, area) in [(Flashpoint, (FP, VETERAN)), (Pvp, (WARZONE, 0))] {
        let mut t = OperationTimerState::default();
        enter(&mut t, kind, area, c.at(0));
        assert!(leave(&mut t, kind, c.at(300)));
        assert!(!t.is_running());
        assert_eq!(t.elapsed_secs(c.at(400)), 300);
    }
}

#[test]
fn flashpoint_final_kill_stops() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    enter(&mut t, Flashpoint, (FP, VETERAN), c.at(0));
    assert!(t.on_final_kill(Flashpoint, c.wall(900), c.at(903)));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(1000)), 900);
}

// ═══════════════════════════════════════════════════════════════════════════
// Disconnects
// ═══════════════════════════════════════════════════════════════════════════

/// A D/C rejoin opens a new log inside the operation: the area kind is seeded from the last
/// log (an operation), then the entry is logged without and with its difficulty
fn rejoin(t: &mut OperationTimerState, now: Now) {
    kind_change(t, Operation, OpenWorld, (OP, 0), now);
    kind_change(t, OpenWorld, Operation, (OP, HM), now);
}

#[test]
fn login_inside_an_operation_keeps_a_running_clock() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    rejoin(&mut t, c.at(300));
    assert!(t.tick(c.at(1000)));
    assert_eq!(t.elapsed_secs(c.at(1000)), 1000);
}

#[test]
fn login_inside_an_operation_keeps_a_stopped_clock() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.on_final_kill(Operation, c.wall(500), c.at(500));
    rejoin(&mut t, c.at(600));
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(700)), 500);
}

// ═══════════════════════════════════════════════════════════════════════════
// Restore and historical opens
// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn restore_backfills_from_the_run_start() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    assert!(t.backfill(c.wall(100), c.at(400)));
    assert!(t.is_running());
    assert_eq!(t.elapsed_secs(c.at(500)), 400);
}

#[test]
fn restore_leaves_a_running_clock_alone() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    assert!(!t.backfill(c.wall(300), c.at(400)));
    assert_eq!(t.elapsed_secs(c.at(500)), 500);
}

#[test]
fn manual_pause_blocks_the_backfill() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.manual_stop(c.at(100));
    assert!(!t.backfill(c.wall(0), c.at(400)));
    assert!(!t.is_running());
}

#[test]
fn backfill_is_capped_at_a_run_length() {
    let c = Clock::new();
    let mut t = OperationTimerState::default();
    t.backfill(c.wall(0), c.at(10 * 3600));
    assert_eq!(t.elapsed_secs(c.at(10 * 3600)), 4 * 3600);
}

#[test]
fn historical_open_zeroes() {
    let c = Clock::new();
    let mut t = running_op(&c, 0);
    t.manual_stop(c.at(100));
    assert!(t.reset());
    assert!(!t.is_running());
    assert_eq!(t.elapsed_secs(c.at(200)), 0);
}
