//! In-memory index over the per-log history files.
//!
//! Built lazily and refreshed by mtime: each call to `refresh` stats the
//! history directory and re-parses only files that are new or changed, so the
//! app's own writes and external backfills are both picked up without any
//! invalidation plumbing. Rows are compact `PullRow`s; everything else is a
//! linear scan over them (< 10k rows for a heavy raider).

mod dummy;
mod filter;
mod identity;
mod pvp;
mod query;
mod rows;
mod run_queries;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hashbrown::{HashMap, HashSet};

use baras_types::history::{
    AreaSeen, DummyRow, HistoryStatus, InstanceVisit, LogContinuity, LogLink, PullRow, PvpMatchRow, TimerStart,
};

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use crate::encounter::PhaseType;
use dummy::dummy_rows;
use pvp::pvp_rows;
use rows::row_from;

pub use identity::Rename;

struct IndexedLog {
    modified: SystemTime,
    /// Where the log should be; existence is checked at query time
    log_path: PathBuf,
    /// Logging character ("Unknown" when the log never named one)
    character: String,
    /// Server display name from the first pull that recorded one; empty otherwise
    server: String,
    /// Player id from the log, 0 when the file never recorded one. `character`
    /// and `server` follow it to the newest log; these two stay as logged.
    player_id: i64,
    logged_name: String,
    logged_server: String,
    /// Log start from the filename, local time taken as UTC millis (see `PullRow::start_ms`)
    started_ms: i64,
    /// Written by an older store version, or from log bytes that have since
    /// changed. Decided at load time from the file header.
    stale: bool,
    rows: Vec<PullRow>,
    /// Warzone matches and arena rounds, kept out of `rows` so the boss views
    /// never see them
    pvp: Vec<PvpMatchRow>,
    /// Training dummy kills; the dummy parses in `rows` are there for the
    /// library only and never reach the boss views
    dummy: Vec<DummyRow>,
    timer_starts: Vec<TimerStart>,
    visits: Vec<InstanceVisit>,
    continuity: LogContinuity,
    areas: Vec<AreaSeen>,
}

/// What one log's history says about its content and its neighbours.
#[derive(Clone, Copy)]
pub struct LogFacts<'a> {
    /// Every area entered; empty for files written before areas were recorded
    pub areas: &'a [AreaSeen],
    /// Instanced visits, including one a resumed log never named with an
    /// `AreaEntered` line
    pub visits: &'a [InstanceVisit],
    pub continuity: &'a LogContinuity,
    /// Filename of the log that resumed this one after a crash or disconnect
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

/// What a refresh found that the caller may want to act on.
#[derive(Debug, Default)]
pub struct RefreshReport {
    /// Per-fight Parsely links from pre-versioning files:
    /// `(log filename, pull start_ms, link)`. Adopt into `LibraryMeta`.
    pub legacy_parsely: Vec<(String, i64, String)>,
}

#[derive(Default)]
pub struct PullIndex {
    logs: HashMap<String, IndexedLog>,
    /// Resumed log filename -> the log that resumed it (see `LogContinuity::resumed_from`)
    continued_in: HashMap<String, String>,
    renames: Vec<Rename>,
}

impl PullIndex {
    /// Sync with the history directory. `log_dir` is the fallback location
    /// for logs recorded before paths were stored.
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
                    tracing::warn!(path = %path.display(), error = %e, "Skipping unreadable history file")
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

    /// The name a log's character goes by now
    pub fn character_of(&self, history_file: &str) -> Option<&str> {
        self.logs.get(history_file).map(|l| l.character.as_str())
    }

    /// Files written before area ids were recorded carry 0. The same area
    /// name in any re-scanned log tells us the id, which gives those rows
    /// definition order and run detection without waiting for their re-scan.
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

    /// Health line for the Library header. `live` is the log being tailed,
    /// which is always behind its history file and must not count as stale.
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

    /// Rows of one log, for library joins (pull/kill counts, dummy-only).
    pub fn rows_for(&self, log_filename: &str) -> &[PullRow] {
        self.log_info(log_filename).map_or(&[], |(rows, _)| rows)
    }

    /// `(rows, stale)` for one log; None when it has no history file.
    pub fn log_info(&self, log_filename: &str) -> Option<(&[PullRow], bool)> {
        self.logs
            .get(history_file_name(log_filename).as_str())
            .map(|l| (l.rows.as_slice(), l.stale))
    }

    /// None when the log has no history file.
    pub fn facts_for(&self, log_filename: &str) -> Option<LogFacts<'_>> {
        let log = self.logs.get(history_file_name(log_filename).as_str())?;
        Some(LogFacts {
            areas: &log.areas,
            visits: &log.visits,
            continuity: &log.continuity,
            continued_in: self.continued_in.get(log_filename).map(String::as_str),
        })
    }

    /// Every indexed log with its character, for the roster
    pub fn logs(&self) -> impl Iterator<Item = LogRef<'_>> {
        self.logs.iter().map(|(filename, l)| LogRef {
            filename,
            character: &l.character,
            server: &l.server,
            started_ms: l.started_ms,
            rows: &l.rows,
        })
    }
}

/// One log as the roster sees it
pub struct LogRef<'a> {
    pub filename: &'a str,
    pub character: &'a str,
    pub server: &'a str,
    pub started_ms: i64,
    pub rows: &'a [PullRow],
}

impl IndexedLog {
    /// `(path, archived)`: the log on disk, else whether the archive has it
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

    /// The log's path when it is on disk
    fn existing_path(&self) -> Option<String> {
        self.log_path
            .is_file()
            .then(|| self.log_path.to_string_lossy().into_owned())
    }
}

/// The log filename an index key (`<log stem>.json`) stands for.
fn log_file_name(history_name: &str) -> String {
    format!("{}.txt", history_name.strip_suffix(".json").unwrap_or(history_name))
}

/// Old store version, or the log (in the directory or the archive) no longer
/// matches the header. A log that is gone from both is not stale: there is
/// nothing to re-scan from, so a deleted log's old-version history must not
/// count toward "need a scan".
fn is_stale(history: &LogHistory, log_path: &Path) -> bool {
    let header = history.header();
    match std::fs::metadata(log_path) {
        Ok(meta) => !header.is_current(&meta),
        Err(_) => crate::library::archived_log(&history.filename).is_some_and(|a| !a.history_current(&header)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{AreaCatalog, LibraryMeta};
    use baras_types::history::PullFilter;

    /// Dev benchmark against the real history store (skipped in CI).
    /// `cargo test -p baras-core --lib history::index -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn refresh_timing_on_real_store() {
        let mut index = PullIndex::default();
        let t = std::time::Instant::now();
        index.refresh(Path::new(".")).unwrap();
        let cold = t.elapsed();
        let t = std::time::Instant::now();
        index.refresh(Path::new(".")).unwrap();
        let warm = t.elapsed();
        let t = std::time::Instant::now();
        let filter = PullFilter::default();
        let (catalog, meta) = (AreaCatalog::default(), LibraryMeta::default());
        let overview = index.overview(&filter, &catalog, &meta);
        let pulls = index.pulls(
            &overview.bosses[0].operation,
            &overview.bosses[0].boss,
            &filter,
            &catalog,
            &meta,
        );
        let query = t.elapsed();
        println!(
            "logs={} bosses={} first_boss_pulls={} cold={cold:?} warm={warm:?} query={query:?}",
            index.logs.len(),
            overview.bosses.len(),
            pulls.len()
        );
    }

    /// `cargo test -p baras-core --lib history::index::tests::renames_on_real_store -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn renames_on_real_store() {
        let mut index = PullIndex::default();
        index.refresh(Path::new(".")).unwrap();
        println!("{:#?}\n{:?}", index.renames(), index.name_changes());
        let names = index
            .overview(&PullFilter::default(), &AreaCatalog::default(), &LibraryMeta::default())
            .characters;
        assert!(!names.iter().any(|n| n == "Simonsnipes" || n == "Meltadd"), "{names:?}");
        assert!(index.logs().all(|l| l.character != "Simonsnipes"));
    }
}
