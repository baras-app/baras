//! Run views: runs are rebuilt from the indexed rows on every query.

use baras_engine::facts::AreaCatalog;
use baras_types::history::{PullFilter, RunDetail, RunLink, RunSummary};

use super::filter::run_matches;
use super::{IndexedLog, PullIndex};
use crate::history::history_dir;
use crate::history::meta::LibraryMeta;
use crate::history::runs::{BuiltRun, RunSource, apply_meta, build_runs, run_detail};
use crate::history::store::{LogHistory, PullRecord, TrashRecord, history_file_name};

impl PullIndex {
    pub fn runs(&self, catalog: &AreaCatalog, filter: &PullFilter, meta: &LibraryMeta) -> Vec<RunSummary> {
        let filter = &*self.resolved(filter);
        let mut out: Vec<RunSummary> = self
            .built_runs(catalog, meta)
            .into_iter()
            .map(|r| r.summary)
            .filter(|r| run_matches(r, filter))
            .collect();
        out.sort_by(|a, b| b.started.cmp(&a.started));
        out
    }

    /// Pull and trash records come from the history files of every log the run touches.
    pub fn run_detail(
        &self,
        log_filename: &str,
        start_ms: i64,
        catalog: &AreaCatalog,
        meta: &LibraryMeta,
    ) -> Option<RunDetail> {
        let logs = self.sorted_logs();
        let built = self
            .runs_over(&logs, catalog, meta)
            .into_iter()
            .find(|r| r.summary.filename == log_filename && r.summary.start_ms == start_ms)?;
        // A run can span logs, so each pull opens in its own
        let rows = built
            .rows
            .iter()
            .map(|r| {
                let mut row = (*r).clone();
                if let Some(log) = self.logs.get(history_file_name(&r.filename).as_str()) {
                    (row.path, row.archived) = log.location();
                }
                row.tags = built.summary.tags.clone();
                row
            })
            .collect();
        let dir = history_dir().ok()?;
        let histories: Vec<LogHistory> = built
            .run
            .logs
            .iter()
            .filter_map(|&i| logs.get(i))
            .filter_map(|(name, log)| {
                let mut history = LogHistory::load(&dir.join(name)).ok()?.history;
                // The file keeps the name as logged; the run goes by the current one
                history.relabel_player(&log.character);
                Some(history)
            })
            .collect();
        let records: Vec<&PullRecord> = histories.iter().flat_map(|h| &h.pulls).collect();
        let trash: Vec<&TrashRecord> = histories.iter().flat_map(|h| &h.trash).collect();
        Some(run_detail(built.summary, &built.run, rows, &records, &trash, catalog))
    }

    pub fn run_links(&self, log_filename: &str, catalog: &AreaCatalog, meta: &LibraryMeta) -> Vec<RunLink> {
        self.built_runs(catalog, meta)
            .iter()
            .flat_map(|run| {
                run.rows.iter().filter(|r| r.filename == log_filename).map(|r| RunLink {
                    encounter_id: r.encounter_id,
                    filename: run.summary.filename.clone(),
                    start_ms: run.summary.start_ms,
                    is_flashpoint: run.summary.is_flashpoint,
                })
            })
            .collect()
    }

    /// Every run's pulls as keys `(filename, start_ms)`, hidden runs included
    pub fn run_keys(&self, catalog: &AreaCatalog, meta: &LibraryMeta) -> Vec<Vec<(String, i64)>> {
        self.built_runs(catalog, meta)
            .into_iter()
            .map(|run| run.rows.iter().map(|r| (r.filename.clone(), r.start_ms)).collect())
            .collect()
    }

    /// A run merged from several logs keeps whichever of its old keys carries the tags and note.
    pub(super) fn built_runs(&self, catalog: &AreaCatalog, meta: &LibraryMeta) -> Vec<BuiltRun<'_>> {
        self.runs_over(&self.sorted_logs(), catalog, meta)
    }

    /// By history filename, so equal-time visits chain the same way every query; `Run::logs` index this.
    fn sorted_logs(&self) -> Vec<(&str, &IndexedLog)> {
        let mut logs: Vec<(&str, &IndexedLog)> = self.logs.iter().map(|(n, l)| (n.as_str(), l)).collect();
        logs.sort_by_key(|(name, _)| *name);
        logs
    }

    fn runs_over<'a>(
        &'a self,
        logs: &[(&'a str, &'a IndexedLog)],
        catalog: &AreaCatalog,
        meta: &LibraryMeta,
    ) -> Vec<BuiltRun<'a>> {
        let sources: Vec<RunSource> = logs
            .iter()
            .map(|(_, log)| {
                let (path, archived) = log.location();
                RunSource {
                    rows: &log.rows,
                    visits: &log.visits,
                    timer_starts: &log.timer_starts,
                    path,
                    archived,
                    character: &log.character,
                }
            })
            .collect();
        let mut runs = build_runs(&sources, catalog);
        for run in &mut runs {
            let found = run.rows.iter().find_map(|r| meta.run(&r.filename, r.start_ms));
            apply_meta(&mut run.summary, found.cloned());
        }
        runs
    }
}
