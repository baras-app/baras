use baras_types::AreaType;
use baras_types::history::InstanceVisit;

use super::{AreaCatalog, AreaDef, CatalogBoss, FightAt, Run, RunFight, RunLog, close_open_visit, runs};
use crate::fight::FightKind;
use crate::fight::summary::FinishedFight;
use crate::game_time::GameTime;

const AREA: i64 = 7;

fn at(secs: i64) -> GameTime {
    GameTime::from_iso("2026-11-27T20:00:00").unwrap().plus_secs(secs)
}

fn areas() -> AreaCatalog {
    let boss = |name: &str, is_final| CatalogBoss {
        name: name.into(),
        is_final,
        optional: false,
        difficulties: Vec::new(),
    };
    let area = AreaDef {
        name: "Op".into(),
        area_type: AreaType::Operation,
        bosses: vec![boss("A", false), boss("B", true)],
        timer: None,
    };
    [(AREA, area)].into_iter().collect()
}

fn fight(start: i64, boss: &'static str, success: bool, duration_secs: i64) -> RunFight<'static> {
    RunFight {
        start: at(start),
        duration_secs,
        kind: FightKind::Operation,
        area_id: AREA,
        area_name: "Op",
        difficulty: "8 Player Master",
        boss: Some(boss),
        success,
    }
}

fn visit(entered: i64, left: Option<i64>) -> InstanceVisit {
    InstanceVisit {
        area_id: AREA,
        difficulty_id: 1,
        entered: at(entered).iso(),
        left: left.map(|l| at(l).iso()).unwrap_or_default(),
        ..Default::default()
    }
}

fn visit_p(entered: i64, left: i64, prefix: i64) -> InstanceVisit {
    InstanceVisit {
        prefix,
        min_ctr: 1,
        max_ctr: 1,
        ..visit(entered, Some(left))
    }
}

fn log<'a>(fights: &[RunFight<'a>], visits: &'a [InstanceVisit]) -> RunLog<'a> {
    RunLog {
        character: "Me",
        fights: fights.to_vec(),
        visits,
        run_starts: &[],
    }
}

fn runs_of(fights: &[RunFight], visits: &[InstanceVisit]) -> Vec<Run> {
    runs(&[log(fights, visits)], &areas())
}

#[test]
fn window_from_entry_to_final_kill() {
    let fights = [fight(600, "A", true, 100), fight(1500, "B", true, 200)];
    let runs = runs_of(&fights, &[visit(0, Some(4000))]);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].in_instance, Some((at(0), at(1700))));
    assert_eq!((runs[0].cleared, runs[0].kills, runs[0].bosses_total), (true, 2, 2));
}

#[test]
fn second_run_in_visit_starts_at_previous_kill() {
    // Trash and fights out of order change nothing
    let trash = RunFight {
        boss: None,
        ..fight(300, "", true, 20)
    };
    let fights = [
        fight(2000, "A", false, 60),
        trash,
        fight(600, "A", true, 100),
        fight(1500, "B", true, 200),
    ];
    let runs = runs_of(&fights, &[visit(0, Some(4000))]);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].in_instance, Some((at(0), at(1700))));
    assert_eq!(
        runs[0].fights,
        [FightAt { log: 0, fight: 2 }, FightAt { log: 0, fight: 3 }]
    );
    assert_eq!(runs[1].in_instance, Some((at(1700), at(4000))));
    assert_eq!(runs[1].fights, [FightAt { log: 0, fight: 0 }]);
    assert!(!runs[1].cleared);
}

#[test]
fn uncleared_run_ends_at_visit_left() {
    let fights = [fight(100, "A", false, 60)];
    let runs = runs_of(&fights, &[visit(0, Some(3000))]);
    assert_eq!(runs[0].in_instance, Some((at(0), at(3000))));
    // No exit logged and no final kill: no honest window
    let runs = runs_of(&fights, &[visit(0, None)]);
    assert_eq!(runs[0].in_instance, None);
}

#[test]
fn trash_visit_before_first_boss_joins_run() {
    // Trash, a trip to the fleet, then the bosses in the same instance
    let fights = [fight(600, "A", true, 100), fight(1500, "B", true, 200)];
    let runs = runs_of(&fights, &[visit_p(0, 400, 5), visit_p(500, 4000, 5)]);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].in_instance, Some((at(0), at(1700))));
}

#[test]
fn relog_trash_visit_joins_open_run() {
    // Boss A down, a crash, the relog lands in a new log and a rebuilt instance
    let first_visits = [visit_p(0, 800, 5)];
    let second_visits = [visit_p(900, 2000, 9)];
    let logs = [
        log(&[fight(600, "A", true, 100)], &first_visits),
        log(&[], &second_visits),
    ];
    let runs = runs(&logs, &areas());
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].logs, [0, 1]);
    assert_eq!(runs[0].in_instance, Some((at(0), at(2000))));
}

#[test]
fn cleared_run_from_old_history_has_no_window() {
    // BARAS's history version 8: its visits carry no exit, and older ones have no visits
    let fights = [fight(600, "A", true, 100), fight(1500, "B", true, 200)];
    assert_eq!(runs_of(&fights, &[visit(0, None)])[0].in_instance, None);
    let runs = runs_of(&fights, &[]);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].in_instance, None);
}

#[test]
fn open_visit_left_falls_back_to_last_combat_end() {
    let fight = |end: i64| FinishedFight {
        ended_at: Some(at(end)),
        ..Default::default()
    };
    let fights = [fight(1800), fight(4200)];
    let out = close_open_visit(&[visit(-3600, Some(-600)), visit(0, None)], &fights);
    assert_eq!(out[0].left, at(-600).iso());
    assert_eq!(out[1].left, at(4200).iso());
    let out = close_open_visit(&[visit(7200, None)], &fights);
    assert_eq!(out[0].left, at(7200).iso());
}
