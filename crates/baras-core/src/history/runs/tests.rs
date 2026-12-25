use baras_engine::facts::{AreaCatalog, AreaDef, CatalogBoss};
use baras_types::AreaType;
use baras_types::history::{FightDeath, InstanceVisit, PullRow, Totals};

use super::{BuiltRun, RunSource, build_runs, run_detail};
use crate::history::store::{PullRecord, RosterLine, TrashLine, TrashRecord};
use crate::history::time::{iso_of, start_ms_of};

const AREA: i64 = 7;
const DIFF: &str = "8 Player Master";

fn base() -> i64 {
    start_ms_of("2026-11-27T20:00:00").unwrap()
}

fn at(s: i64) -> i64 {
    base() + s * 1000
}

fn catalog() -> AreaCatalog {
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

#[test]
fn summary_of_a_cleared_run() {
    let rows = [row(600, "A", true, 100), row(1500, "B", true, 200)];
    let visits = [visit(0, Some(4000))];
    let runs = build(&rows, &visits, &catalog());
    assert_eq!(runs.len(), 1);
    let run = &runs[0].summary;
    assert_eq!((run.cleared, run.pulls, run.kills), (true, 2, 2));
    assert_eq!((run.span_secs, run.instance_secs), (1100, Some(1700)));
    assert_eq!(
        (run.started.as_str(), run.ended.as_str()),
        (iso_of(at(600)).as_str(), iso_of(at(1700)).as_str())
    );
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
            .map(|n| FightDeath {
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
    run_detail(built.summary, &built.run, rows, &records, &trash, &cat)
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
