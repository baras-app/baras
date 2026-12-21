//! Area definitions install in one step, and a restore keeps a start the worker already recorded

use baras_types::history::{InstanceVisit, TimerStart};

use super::SessionCache;
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss, OperationTimerStart, TrashCombatEnd};
use crate::encounter::PhaseType;
use crate::encounter::summary::EncounterSummary;

const AREA: i64 = 833571547775792;
const OTHER_AREA: i64 = 137438989504;

fn defs() -> AreaDefinitions {
    AreaDefinitions {
        bosses: vec![LoadedBoss::new(BossEncounterDefinition::default())],
        timer_start: Some(OperationTimerStart {
            difficulties: Vec::new(),
            position: Vec::new(),
        }),
        combat_end: Some(TrashCombatEnd {
            difficulties: Vec::new(),
            final_kills: vec![1],
            lingering: Vec::new(),
        }),
    }
}

fn cache_in(area_id: i64) -> SessionCache {
    let mut cache = SessionCache::default();
    cache.current_area.area_id = area_id;
    cache
}

fn start(area_id: i64, time: &str) -> TimerStart {
    TimerStart {
        area_id,
        difficulty_id: 0,
        time: time.to_string(),
    }
}

#[test]
fn install_sets_bosses_and_both_rules() {
    let mut cache = cache_in(AREA);
    cache.install_area_definitions(AREA, defs(), false);
    assert_eq!(cache.boss_definitions().len(), 1);
    assert_eq!(cache.current_encounter().boss_definitions().len(), 1);
    assert!(cache.pending_timer_start().is_some());
    assert!(cache.combat_end().is_some());
}

#[test]
fn entry_rearms_and_edit_reload_keeps_a_fired_start() {
    let at = chrono::NaiveDateTime::parse_from_str("2026-12-18T20:00:00", "%Y-%m-%dT%H:%M:%S").unwrap();
    let mut cache = cache_in(AREA);
    cache.install_area_definitions(AREA, defs(), false);
    cache.mark_timer_start_fired(at);

    cache.install_area_definitions(AREA, defs(), true);
    assert!(
        cache.pending_timer_start().is_none(),
        "edit reload re-armed a fired start"
    );

    cache.install_area_definitions(AREA, defs(), false);
    assert!(cache.pending_timer_start().is_some(), "area entry kept the old start");
}

#[test]
fn restore_marks_fired_only_for_a_crossing_in_this_instance() {
    let restored = |starts: Vec<TimerStart>| {
        let mut cache = cache_in(AREA);
        cache.current_area.difficulty_id = HM;
        cache.current_area.entered_at = Some(time("2026-12-18T20:00:00"));
        cache.timer_starts = starts;
        cache.install_area_definitions(AREA, defs(), false);
        cache.restore_timer_start_fired();
        cache.pending_timer_start().is_some()
    };
    assert!(
        !restored(vec![start(AREA, "2026-12-18T20:05:00")]),
        "crossing in this instance"
    );
    assert!(
        restored(vec![start(AREA, "2026-12-18T19:30:00")]),
        "crossing in an earlier instance"
    );
    assert!(
        restored(vec![start(OTHER_AREA, "2026-12-18T20:05:00")]),
        "crossing in another area"
    );
    assert!(restored(Vec::new()), "no crossing");
}

// ═══════════════════════════════════════════════════════════════════════════
// Run clock start after a restore
// ═══════════════════════════════════════════════════════════════════════════

const HM: i64 = crate::game_data::difficulty_id::VETERAN_8;
const FP_VETERAN: i64 = crate::game_data::difficulty_id::VETERAN_4;

fn time(iso: &str) -> chrono::NaiveDateTime {
    chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn visit(area_id: i64, entered: &str) -> InstanceVisit {
    InstanceVisit {
        area_id,
        difficulty_id: HM,
        entered: entered.to_string(),
        ..Default::default()
    }
}

/// A boss pull in `area_id` of the instance entered at `instance_entered`
fn pull(area_id: i64, instance_entered: &str, start: &str) -> EncounterSummary {
    EncounterSummary {
        encounter_type: PhaseType::Raid,
        area_id,
        instance_entered: Some(instance_entered.to_string()),
        start_time: Some(start.to_string()),
        ..Default::default()
    }
}

/// A cache as a worker restore leaves it, in an operation entered at `entered`
fn restored_op(
    entered: &str,
    visits: Vec<InstanceVisit>,
    pulls: Vec<EncounterSummary>,
    starts: Vec<TimerStart>,
) -> SessionCache {
    let mut cache = cache_in(AREA);
    cache.current_area.difficulty_id = HM;
    cache.current_area.entered_at = Some(time(entered));
    cache.visits = visits;
    for summary in pulls {
        cache.encounter_history.add(summary);
    }
    cache.timer_starts = starts;
    cache.restore_lineage();
    cache.install_area_definitions(AREA, defs(), false);
    cache.restore_timer_start_fired();
    cache
}

#[test]
fn flashpoint_runs_from_its_entry() {
    let mut cache = cache_in(AREA);
    cache.current_area.difficulty_id = FP_VETERAN;
    cache.current_area.entered_at = Some(time("2026-12-18T20:00:00"));
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:00:00")));
}

#[test]
fn open_world_has_no_run() {
    let mut cache = cache_in(OTHER_AREA);
    cache.current_area.entered_at = Some(time("2026-12-18T20:00:00"));
    assert_eq!(cache.recorded_run_start(), None);
}

#[test]
fn operation_runs_from_its_crossing_in_this_instance() {
    let cache = restored_op(
        "2026-12-18T20:00:00",
        vec![visit(AREA, "2026-12-18T19:00:00"), visit(AREA, "2026-12-18T20:00:00")],
        vec![
            pull(AREA, "2026-12-18T19:00:00", "2026-12-18T19:10:00"),
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00"),
        ],
        vec![start(AREA, "2026-12-18T19:01:00"), start(AREA, "2026-12-18T20:02:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:02:00")));
    assert!(cache.pending_timer_start().is_none());
}

#[test]
fn operation_without_a_crossing_runs_from_its_first_pull() {
    let cache = restored_op(
        "2026-12-18T20:00:00",
        vec![visit(AREA, "2026-12-18T20:00:00")],
        vec![
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00"),
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:30:00"),
        ],
        Vec::new(),
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:10:00")));
    assert!(cache.pending_timer_start().is_some());
}

#[test]
fn operation_return_after_zoning_out_keeps_the_first_crossing() {
    // A fight after the return judged the visit: same instance
    let cache = restored_op(
        "2026-12-18T20:30:00",
        vec![visit(AREA, "2026-12-18T20:00:00"), visit(AREA, "2026-12-18T20:30:00")],
        vec![
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00"),
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:40:00"),
        ],
        vec![start(AREA, "2026-12-18T20:01:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:01:00")));
    assert!(cache.pending_timer_start().is_none());
}

#[test]
fn operation_crossed_and_restarted_before_any_fight() {
    let cache = restored_op(
        "2026-12-18T21:00:00",
        vec![visit(AREA, "2026-12-18T21:00:00")],
        Vec::new(),
        vec![start(AREA, "2026-12-18T21:02:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T21:02:00")));
    assert!(cache.pending_timer_start().is_none());
}

#[test]
fn operation_reset_crossed_and_restarted_before_any_fight() {
    let cache = restored_op(
        "2026-12-18T21:00:00",
        vec![visit(AREA, "2026-12-18T20:00:00"), visit(AREA, "2026-12-18T21:00:00")],
        vec![pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00")],
        vec![start(AREA, "2026-12-18T20:01:00"), start(AREA, "2026-12-18T21:02:00")],
    );
    // Read as a return until the first fight judges the reset (InstanceReset restarts the clock)
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:01:00")));
    assert!(cache.pending_timer_start().is_none());
}

#[test]
fn operation_return_before_any_fight_since() {
    // Nothing judged the return yet: same area and difficulty reads as a return
    let cache = restored_op(
        "2026-12-18T20:30:00",
        vec![visit(AREA, "2026-12-18T20:00:00"), visit(AREA, "2026-12-18T20:30:00")],
        vec![pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00")],
        vec![start(AREA, "2026-12-18T20:01:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:01:00")));
    assert!(cache.pending_timer_start().is_none());
}
