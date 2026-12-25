//! What Raid Summaries shows of the runs in the history. Which pulls make a run and whether it was cleared is
//! `baras_engine::facts::runs`' answer. Nothing is stored: runs are rebuilt on every query.

mod recap;
mod summary;
#[cfg(test)]
mod tests;

use baras_engine::facts::{AreaCatalog, Run, RunFight, RunLog, runs};
use baras_engine::fight::FightKind;

use baras_types::history::{InstanceVisit, PullRow, RunMeta, RunSummary, TimerStart};

use super::time::game_time;
use summary::summarize;

pub(super) use recap::run_detail;

pub(super) fn end_ms(r: &PullRow) -> i64 {
    r.start_ms + r.duration_seconds * 1000
}

pub(super) struct RunSource<'a> {
    pub rows: &'a [PullRow],
    pub visits: &'a [InstanceVisit],
    pub timer_starts: &'a [TimerStart],
    pub path: Option<String>,
    pub archived: bool,
    pub character: &'a str,
}

/// `run.logs` index the sources
pub(super) struct BuiltRun<'a> {
    pub summary: RunSummary,
    pub rows: Vec<&'a PullRow>,
    pub run: Run,
}

fn run_pull(r: &PullRow) -> RunFight<'_> {
    RunFight {
        start: game_time(r.start_ms),
        duration_secs: r.duration_seconds,
        kind: match (r.is_operation, r.is_flashpoint) {
            (_, true) => FightKind::Flashpoint,
            (true, _) => FightKind::Operation,
            _ => FightKind::OpenWorld,
        },
        area_id: r.area_id,
        area_name: &r.operation,
        difficulty: &r.difficulty,
        boss: Some(&r.boss),
        success: r.success,
    }
}

pub(super) fn build_runs<'a>(sources: &[RunSource<'a>], catalog: &AreaCatalog) -> Vec<BuiltRun<'a>> {
    let logs: Vec<RunLog> = sources
        .iter()
        .map(|source| RunLog {
            character: source.character,
            fights: source.rows.iter().map(run_pull).collect(),
            visits: source.visits,
            run_starts: source.timer_starts,
        })
        .collect();
    runs(&logs, catalog)
        .into_iter()
        .map(|run| {
            let rows: Vec<&PullRow> = run.fights.iter().map(|at| &sources[at.log].rows[at.fight]).collect();
            let source = &sources[run.fights[0].log];
            BuiltRun {
                summary: summarize(&run, &rows, source, catalog),
                rows,
                run,
            }
        })
        .collect()
}

pub(super) fn apply_meta(run: &mut RunSummary, meta: Option<RunMeta>) {
    if let Some(m) = meta {
        run.tags = m.tags;
        run.note = m.note;
        run.hidden = m.hidden;
    }
}
