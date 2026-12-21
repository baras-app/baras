//! Run windows and whole-run totals.

use baras_types::history::{InstanceVisit, PullDeath, PullRow, Totals};

use super::catalog::AreaCatalog;
use super::recap::run_detail;
use super::record::{PullRecord, RosterLine};
use super::runs::{BuiltRun, RunSource, build_runs};
use super::time::{iso_of, start_ms_of};
use super::trash::{TrashLine, TrashRecord};

const AREA: i64 = 7;
const DIFF: &str = "8 Player Master";

fn base() -> i64 {
    start_ms_of("2026-11-27T20:00:00").unwrap()
}

fn at(s: i64) -> i64 {
    base() + s * 1000
}

fn catalog() -> AreaCatalog {
    AreaCatalog::with_area(AREA, "Op", &[("A", false), ("B", true)])
}

fn row(s: i64, boss: &str, success: bool, dur: i64) -> PullRow {
    PullRow {
        filename: "log.txt".into(),
        start_ms: at(s),
        timestamp: iso_of(at(s)),
        character: "Me".into(),
        operation: "Op".into(),
        area_id: AREA,
        difficulty: DIFF.into(),
        boss: boss.into(),
        success,
        duration_seconds: dur,
        is_operation: true,
        ..Default::default()
    }
}

fn visit(entered: i64, left: Option<i64>) -> InstanceVisit {
    InstanceVisit {
        area_id: AREA,
        difficulty_id: 1,
        entered: iso_of(at(entered)),
        left: left.map(|l| iso_of(at(l))).unwrap_or_default(),
        ..Default::default()
    }
}

fn build<'a>(rows: &'a [PullRow], visits: &'a [InstanceVisit], cat: &AreaCatalog) -> Vec<BuiltRun<'a>> {
    let src = RunSource {
        rows,
        visits,
        timer_starts: &[],
        path: None,
        archived: false,
        character: "Me",
    };
    build_runs(&[src], cat)
}

#[test]
fn window_from_entry_to_final_kill() {
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let visits = [visit(0, Some(4000))];
    let runs = build(&rows, &visits, &catalog());
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].window, Some((at(0), at(1700))));
    assert_eq!(runs[0].summary.instance_secs, Some(1700));
}

#[test]
fn second_run_in_visit_starts_at_previous_kill() {
    let rows = [
        row(600, "A", true, 100),
        row(1500, "B", true, 200),
        row(2000, "A", false, 60),
    ];
    let visits = [visit(0, Some(4000))];
    let runs = build(&rows, &visits, &catalog());
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].window, Some((at(0), at(1700))));
    assert_eq!(runs[1].window, Some((at(1700), at(4000))));
    assert_eq!(runs[1].summary.instance_secs, Some(2300));
}

#[test]
fn uncleared_run_ends_at_visit_left() {
    let rows = [row(100, "A", false, 60)];
    let (left, open) = ([visit(0, Some(3000))], [visit(0, None)]);
    let runs = build(&rows, &left, &catalog());
    assert_eq!(runs[0].window, Some((at(0), at(3000))));
    // No exit logged and no final kill: no honest window
    let runs = build(&rows, &open, &catalog());
    assert_eq!(runs[0].window, None);
    assert_eq!(runs[0].summary.instance_secs, None);
}

fn visit_p(entered: i64, left: i64, prefix: i64) -> InstanceVisit {
    InstanceVisit {
        prefix,
        min_ctr: 1,
        max_ctr: 1,
        ..visit(entered, Some(left))
    }
}

#[test]
fn trash_visit_before_first_boss_joins_run() {
    // Trash, a trip to the fleet, then the bosses in the same instance
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let visits = [visit_p(0, 400, 5), visit_p(500, 4000, 5)];
    let runs = build(&rows, &visits, &catalog());
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].window, Some((at(0), at(1700))));
}

#[test]
fn relog_trash_visit_joins_open_run() {
    // Boss A down, a crash, the relog lands in a new log and a rebuilt instance
    let first = [row(600, "A", true, 100)];
    let first_visits = [visit_p(0, 800, 5)];
    let second_visits = [visit_p(900, 2000, 9)];
    let cat = catalog();
    let srcs = [
        RunSource {
            rows: &first,
            visits: &first_visits,
            timer_starts: &[],
            path: None,
            archived: false,
            character: "Me",
        },
        RunSource {
            rows: &[],
            visits: &second_visits,
            timer_starts: &[],
            path: None,
            archived: false,
            character: "Me",
        },
    ];
    let runs = build_runs(&srcs, &cat);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].srcs, vec![0, 1]);
    assert_eq!(runs[0].window, Some((at(0), at(2000))));
}

#[test]
fn cleared_run_from_old_history_has_no_window() {
    // Version 8 visits carry no exit, and their pulls no totals
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let visits = [visit(0, None)];
    let runs = build(&rows, &visits, &catalog());
    assert_eq!(runs[0].window, None);
}

#[test]
fn legacy_run_has_no_window() {
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let runs = build(&rows, &[], &catalog());
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].window, None);
}

// ─── Totals ──────────────────────────────────────────────────────────────

fn dmg(damage: i64) -> Totals {
    Totals {
        damage,
        healing: damage / 2,
        ..Default::default()
    }
}

fn record(s: i64, dur: i64, roster: &[(&str, i64)], deaths: &[&str]) -> PullRecord {
    PullRecord {
        start_ms: at(s),
        duration_secs: dur,
        roster: roster
            .iter()
            .map(|(n, d)| RosterLine {
                name: n.to_string(),
                totals: dmg(*d),
                ..Default::default()
            })
            .collect(),
        deaths: deaths
            .iter()
            .map(|n| PullDeath {
                entity_id: 0,
                name: n.to_string(),
                secs: 1.0,
                killer: 0,
            })
            .collect(),
        ..Default::default()
    }
}

fn trash(s: i64, area_id: i64, roster: &[(&str, i64)], deaths: &[&str]) -> TrashRecord {
    TrashRecord {
        start_ms: at(s),
        duration_secs: 20,
        area_id,
        difficulty: DIFF.into(),
        roster: roster
            .iter()
            .map(|(n, d)| TrashLine {
                name: n.to_string(),
                totals: dmg(*d),
            })
            .collect(),
        deaths: deaths.iter().map(|n| n.to_string()).collect(),
    }
}

fn detail(records: &[PullRecord], trash: &[TrashRecord]) -> baras_types::history::RunDetail {
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let visits = [visit(0, Some(4000))];
    let cat = catalog();
    let built = build(&rows, &visits, &cat).remove(0);
    let rows: Vec<PullRow> = built.rows.iter().map(|r| (*r).clone()).collect();
    let records: Vec<&PullRecord> = records.iter().collect();
    let trash: Vec<&TrashRecord> = trash.iter().collect();
    run_detail(built.summary, rows, &records, &trash, built.window, &cat)
}

#[test]
fn trash_in_window_is_summed() {
    let records = [
        record(600, 100, &[("Ana", 1000)], &[]),
        record(1500, 200, &[("Ana", 2000)], &[]),
    ];
    let trash = [
        trash(300, AREA, &[("Ana", 10)], &[]),
        trash(1000, AREA, &[("Ana", 5)], &[]),
        trash(5000, AREA, &[("Ana", 999)], &[]),
        trash(400, 8, &[("Ana", 999)], &[]),
    ];
    let d = detail(&records, &trash);
    let ana = d.players.iter().find(|p| p.name == "Ana").unwrap();
    assert_eq!(ana.boss, dmg(1000) + dmg(2000));
    assert_eq!(ana.trash.damage, 15);
    assert_eq!((ana.pulls, ana.trash_fights), (2, 2));
    assert_eq!(ana.combat_secs, 100 + 200 + 20 + 20);
    assert_eq!(d.trash.len(), 2);
}

#[test]
fn trash_only_player_listed() {
    let records = [record(600, 100, &[("Ana", 1000)], &[])];
    let d = detail(&records, &[trash(300, AREA, &[("Bob", 50)], &[])]);
    let bob = d.players.iter().find(|p| p.name == "Bob").unwrap();
    assert_eq!((bob.pulls, bob.trash_fights, bob.trash.damage), (0, 1, 50));
    assert_eq!(bob.boss, Totals::default());
}

#[test]
fn deaths_split_boss_trash() {
    let records = [record(600, 100, &[("Ana", 1), ("Bob", 1)], &["Ana", "Bob"])];
    let d = detail(&records, &[trash(300, AREA, &[("Ana", 1)], &["Ana"])]);
    let ana = d.players.iter().find(|p| p.name == "Ana").unwrap();
    assert_eq!((ana.deaths_boss, ana.first_deaths, ana.deaths_trash), (1, 1, 1));
    assert_eq!(ana.deaths_by_boss, vec![1, 0]);
    let bob = d.players.iter().find(|p| p.name == "Bob").unwrap();
    assert_eq!((bob.deaths_boss, bob.first_deaths, bob.deaths_trash), (1, 0, 0));
    assert_eq!(d.trash[0].deaths, 1);
}
