//! Refreshed by mtime: `refresh` re-parses only new or changed history files, so the app's writes and
//! external backfills are picked up without invalidation plumbing. Queries scan `PullRow`s linearly
//! (< 10k rows for a heavy raider).

mod dummy;
mod filter;
mod identity;
mod pvp;
mod query;
mod rows;
mod run_queries;

use baras_engine::shown;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hashbrown::{HashMap, HashSet};

use baras_types::history::{
    AreaSeen, DummyRow, HistoryStatus, InstanceVisit, LogContinuity, LogLink, PullRow, PvpMatchRow, TimerStart,
};

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use baras_engine::encounter::PhaseType;
use baras_engine::facts::Rename;
use dummy::dummy_rows;
use pvp::pvp_rows;
use rows::row_from;

struct IndexedLog {
    modified: SystemTime,
    log_path: PathBuf,
    character: String,
    server: String,
    /// 0 when never recorded. `character` and `server` follow it to the newest log; these two stay as logged.
    player_id: i64,
    logged_name: String,
    logged_server: String,
    started_ms: i64,
    /// Own rating as last logged, fights or not: `(ms, rating, discipline)`
    rating: Option<(i64, u16, String)>,
    /// Older store version, or log bytes changed since; decided from the file header at load.
    stale: bool,
    rows: Vec<PullRow>,
    pvp: Vec<PvpMatchRow>,
    dummy: Vec<DummyRow>,
    timer_starts: Vec<TimerStart>,
    visits: Vec<InstanceVisit>,
    continuity: LogContinuity,
    areas: Vec<AreaSeen>,
}

#[derive(Clone, Copy)]
pub struct LogFacts<'a> {
    pub areas: &'a [AreaSeen],
    pub visits: &'a [InstanceVisit],
    pub continuity: &'a LogContinuity,
    pub continued_in: Option<&'a str>,
}

impl LogFacts<'_> {
    pub fn link(&self) -> LogLink {
        LogLink {
            mid_start: self.continuity.mid_start,
            resumed_from: self.continuity.resumed_from.clone(),
            continued_in: self.continued_in.map(str::to_owned),
        }
    }
}

#[derive(Debug, Default)]
pub struct RefreshReport {
    /// `(log filename, pull start_ms, link)` from pre-versioning files; adopt into `LibraryMeta`.
    pub legacy_parsely: Vec<(String, i64, String)>,
}

#[derive(Default)]
pub struct PullIndex {
    logs: HashMap<String, IndexedLog>,
    continued_in: HashMap<String, String>,
    renames: Vec<Rename>,
}

impl PullIndex {
    pub fn refresh(&mut self, log_dir: &Path) -> std::io::Result<RefreshReport> {
        let mut report = RefreshReport::default();
        let mut seen = HashSet::new();
        for entry in std::fs::read_dir(history_dir()?)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|f| f.to_str()).map(str::to_string) else {
                continue;
            };
            let modified = entry.metadata()?.modified()?;
            seen.insert(name.clone());
            if self.logs.get(&name).is_some_and(|l| l.modified == modified) {
                continue;
            }
            match LogHistory::load(&path) {
                Ok(loaded) => {
                    let history = loaded.history;
                    for (start_ms, link) in loaded.legacy_parsely {
                        report.legacy_parsely.push((history.filename.clone(), start_ms, link));
                    }
                    let log_path = history.log_path(log_dir);
                    let stale = is_stale(&history, &log_path);
                    let rows: Vec<PullRow> = history
                        .pulls
                        .iter()
                        .filter(|p| p.kind != PhaseType::PvP)
                        .map(|p| row_from(&history, p))
                        .collect();
                    let pvp = pvp_rows(&history);
                    let dummy = dummy_rows(&history);
                    let server = rows
                        .iter()
                        .map(|r| r.server.clone())
                        .find(|s| !s.is_empty())
                        .unwrap_or_default();
                    let started_ms = history.started_at.map(|t| t.and_utc().timestamp_millis()).unwrap_or(0);
                    let character = history.character();
                    let rating = history.player.as_ref().and_then(|p| {
                        let ms = p.last_seen_at.map_or(started_ms, |t| t.and_utc().timestamp_millis());
                        Some((ms, p.item_rating?, p.discipline_name.clone()))
                    });
                    self.logs.insert(
                        name,
                        IndexedLog {
                            modified,
                            log_path,
                            player_id: history.player.as_ref().map_or(0, |p| p.entity_id),
                            logged_name: character.clone(),
                            logged_server: server.clone(),
                            character,
                            server,
                            started_ms,
                            rating,
                            stale,
                            rows,
                            pvp,
                            dummy,
                            timer_starts: history.timer_starts,
                            visits: history.visits,
                            continuity: history.continuity,
                            areas: history.areas,
                        },
                    );
                }
                Err(e) => {
                    tracing::warn!(path = %shown(&path), error = %e, "Skipping unreadable history file")
                }
            }
        }
        self.logs.retain(|name, _| seen.contains(name));
        self.continued_in = self
            .logs
            .iter()
            .filter_map(|(name, l)| Some((l.continuity.resumed_from.clone()?, log_file_name(name))))
            .collect();
        self.renames = self.stamp_identities();
        self.backfill_area_ids();
        Ok(report)
    }

    pub fn character_of(&self, history_file: &str) -> Option<&str> {
        self.logs.get(history_file).map(|l| l.character.as_str())
    }

    /// Files written before area ids were recorded carry 0; the same area name in a re-scanned log gives
    /// the id, so those rows get definition order and run detection before their re-scan.
    fn backfill_area_ids(&mut self) {
        let known: HashMap<String, i64> = self
            .rows()
            .filter(|r| r.area_id != 0)
            .map(|r| (r.operation.clone(), r.area_id))
            .collect();
        if known.is_empty() {
            return;
        }
        for row in self
            .logs
            .values_mut()
            .flat_map(|l| l.rows.iter_mut())
            .filter(|r| r.area_id == 0)
        {
            if let Some(id) = known.get(&row.operation) {
                row.area_id = *id;
            }
        }
    }

    pub fn status(&self, live: Option<&Path>) -> HistoryStatus {
        let mut status = HistoryStatus::default();
        for log in self.logs.values() {
            status.logs += 1;
            status.pulls += log.rows.len() as u32;
            if log.stale && live.is_none_or(|l| l != log.log_path) {
                status.stale += 1;
            }
        }
        status
    }

    pub fn rows_for(&self, log_filename: &str) -> &[PullRow] {
        self.log_info(log_filename).map_or(&[], |(rows, _)| rows)
    }

    pub fn log_info(&self, log_filename: &str) -> Option<(&[PullRow], bool)> {
        self.logs
            .get(history_file_name(log_filename).as_str())
            .map(|l| (l.rows.as_slice(), l.stale))
    }

    pub fn facts_for(&self, log_filename: &str) -> Option<LogFacts<'_>> {
        let log = self.logs.get(history_file_name(log_filename).as_str())?;
        Some(LogFacts {
            areas: &log.areas,
            visits: &log.visits,
            continuity: &log.continuity,
            continued_in: self.continued_in.get(log_filename).map(String::as_str),
        })
    }

    pub fn logs(&self) -> impl Iterator<Item = LogRef<'_>> {
        self.logs.iter().map(|(filename, l)| LogRef {
            filename,
            character: &l.character,
            server: &l.server,
            started_ms: l.started_ms,
            rating: l.rating.as_ref().map(|(ms, r, d)| (*ms, *r, d.as_str())),
            rows: &l.rows,
        })
    }
}

pub struct LogRef<'a> {
    pub filename: &'a str,
    pub character: &'a str,
    pub server: &'a str,
    pub started_ms: i64,
    pub rating: Option<(i64, u16, &'a str)>,
    pub rows: &'a [PullRow],
}

impl IndexedLog {
    fn location(&self) -> (Option<String>, bool) {
        let path = self.existing_path();
        let archived = path.is_none()
            && self
                .log_path
                .file_name()
                .and_then(|f| f.to_str())
                .is_some_and(|f| crate::library::archived_log(f).is_some());
        (path, archived)
    }

    fn existing_path(&self) -> Option<String> {
        self.log_path
            .is_file()
            .then(|| self.log_path.to_string_lossy().into_owned())
    }
}

fn log_file_name(history_name: &str) -> String {
    format!("{}.txt", history_name.strip_suffix(".json").unwrap_or(history_name))
}

/// A log gone from both directory and archive is not stale: nothing to re-scan from.
fn is_stale(history: &LogHistory, log_path: &Path) -> bool {
    let header = history.header();
    match std::fs::metadata(log_path) {
        Ok(meta) => !header.is_current(&meta),
        Err(_) => crate::library::archived_log(&history.filename).is_some_and(|a| !a.history_current(&header)),
    }
}
