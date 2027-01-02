use std::path::Path;

use baras_types::InstanceKind;
use jiff::SignedDuration;

use super::RunTimer;
use crate::engine::{Encounters, Engine, TimerScope};
use crate::game_time::GameTime;
use crate::log::Log;

#[test]
fn a_run_goes_on_in_the_next_log_and_ends_at_the_exit_when_nobody_returns() {
    let start = GameTime::from_iso("2026-12-18T20:00:00").unwrap();
    let at = |minutes| start + SignedDuration::from_mins(minutes);
    let mut before = RunTimer {
        kind: InstanceKind::Operation,
        instance: Some((1, 2)),
        ..Default::default()
    };
    before.start(start);

    let mut timer = RunTimer::default();
    timer.go_on_from(before.into_next_log());
    timer.kind = InstanceKind::OpenWorld;
    timer.on_area_kind_changed(InstanceKind::Operation, (3, 0), String::new(), at(30));
    timer.tick(at(39));
    assert_eq!(timer.elapsed_ms(at(39)), 39 * 60_000);
    timer.tick(at(40));
    assert!(!timer.is_running());
    assert_eq!(timer.elapsed_ms(at(50)), 30 * 60_000);
}

/// Out in the open world, in for another try after a reset, and out for good
#[test]
fn every_run_is_kept_until_the_group_left_it() {
    use InstanceKind::{OpenWorld, Operation};
    let start = GameTime::from_iso("2026-12-18T20:00:00").unwrap();
    let at = |minutes| start + SignedDuration::from_mins(minutes);
    let area = crate::game_data::difficulty_id::VETERAN_8;
    let go = |timer: &mut RunTimer, to, minute| {
        let prev = std::mem::replace(&mut timer.kind, to);
        let place = if to == Operation { (1, area) } else { (3, 0) };
        timer.on_area_kind_changed(prev, place, "Op".into(), at(minute));
    };
    let mut timer = RunTimer::default();
    go(&mut timer, Operation, 0);
    timer.restart_from(at(1));
    go(&mut timer, OpenWorld, 6);
    assert_eq!(timer.left_at(), Some(at(6)));
    go(&mut timer, Operation, 8);
    assert_eq!(timer.left_at(), None);
    timer.on_instance_reset(None, at(9));
    timer.restart_from(at(10));
    go(&mut timer, OpenWorld, 30);

    let minutes = |timer: &RunTimer, now| timer.runs(now).map(|r| r.duration_ms / 60_000).collect::<Vec<_>>();
    assert_eq!(minutes(&timer, at(35)), [5, 20]);
    timer.tick(at(40));
    assert_eq!(minutes(&timer, at(50)), [5, 20]);
}

#[test]
fn a_pull_leaves_a_clock_started_or_stopped_by_hand_alone() {
    let start = GameTime::from_iso("2026-12-18T20:00:00").unwrap();
    let at = |minutes| start + SignedDuration::from_mins(minutes);
    let mut timer = RunTimer::default();
    timer.start(at(0));
    timer.restart_from(at(5));
    assert_eq!(timer.elapsed_ms(at(10)), 10 * 60_000);

    timer.pause(at(10));
    timer.restart_from(at(12));
    assert_eq!(timer.elapsed_ms(at(20)), 10 * 60_000);
    timer.start(at(20));
    assert_eq!(timer.elapsed_ms(at(21)), 11 * 60_000);

    timer.reset();
    assert_eq!(timer.elapsed_ms(at(22)), 0);
    timer.restart_from(at(25));
    assert_eq!(timer.elapsed_ms(at(26)), 60_000);
}

/// The timed run by hand from each log: start region, else first boss pull, to the final kill
#[test]
#[ignore = "needs local logs in test-log-files/"]
fn real_runs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let encounters = Encounters::from_folder(root.join("definitions/encounters")).unwrap();
    for (log, minutes, seconds) in [
        // R-4 veteran, with a zone-out on the way
        ("combat_2026-02-01_23_55_14_479011.txt", 36, 38),
        // Dread Palace story, right after a Dread Fortress run
        ("combat_2026-01-26_11_21_30_824316.txt", 32, 42),
        // Ravagers veteran, no start region
        ("combat_2025-12-17_22_57_44_818535.txt", 54, 52),
        // Terror From Beyond, 16 players after 8
        ("combat_2026-01-30_20_32_32_846378.txt", 26, 11),
        // Terror From Beyond master: a reset, and a kill only signalled with the zone-out two minutes later
        ("combat_2026-02-01_21_19_58_079243.txt", 12, 3),
    ] {
        let mut engine = Engine::new().with_encounters(encounters.clone().with_scope(TimerScope::ForPhases));
        let log_path = root.join("test-log-files").join(log);
        engine
            .run(Log::open(log_path).unwrap().events().unwrap(), |_, _| {})
            .unwrap();
        let runs: Vec<_> = engine.run_timer().runs(engine.now().unwrap()).collect();
        let off = |run: &super::Run| run.duration_ms - (minutes * 60 + seconds) * 1000;
        assert!(runs.iter().any(|run| off(run).abs() < 1000), "{log}: {runs:?}");
    }
}
