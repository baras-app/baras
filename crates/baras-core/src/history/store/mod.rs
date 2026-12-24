//! One JSON file per combat log under `~/.config/baras/history/`.
//! Every file is a pure function of (log bytes, `HISTORY_VERSION`,
//! definitions): live tailing and backfill both rewrite it in full through
//! `LogHistory::from_summaries`, so re-running either is harmless.

mod challenge;
#[cfg(test)]
mod challenge_tests;
mod record;
mod trash;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use baras_types::history::{AreaSeen, InstanceVisit, LogContinuity, TimerStart};

use super::{history_dir, is_recordable};
use crate::context::parse_log_filename;
use crate::encounter::summary::EncounterSummary;
use crate::engine::Engine;
use crate::worker::WorkerPlayerDiscipline;
use trash::trash_records;

pub use challenge::ChallengeLine;
pub use record::{PullRecord, RosterLine};
#[cfg(test)]
pub use trash::TrashLine;
pub use trash::TrashRecord;

/// Bump whenever `PullRecord` gains a field that old files cannot default
/// sensibly. Files below this version are "stale" and need a re-scan.
pub const HISTORY_VERSION: u32 = 14;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogHistory {
    #[serde(default)]
    pub version: u32,
    pub filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub character_name: Option<String>,
    /// Enough to replay for a later log that starts mid-instance without either line
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<WorkerPlayerDiscipline>,
    pub started_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub source_len: u64,
    #[serde(default)]
    pub source_mtime: i64,
    pub pulls: Vec<PullRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<TrashRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timer_starts: Vec<TimerStart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visits: Vec<InstanceVisit>,
    #[serde(default)]
    pub continuity: LogContinuity,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<AreaSeen>,
}

/// A still-open last visit is closed at the last combat end (a log ending inside the instance logs no
/// exit), or at its own entry when no fight came after it.
fn close_open_visit(visits: &[InstanceVisit], summaries: &[EncounterSummary]) -> Vec<InstanceVisit> {
    let mut out = visits.to_vec();
    if let Some(last) = out.last_mut()
        && last.left.is_empty()
    {
        last.left = summaries
            .iter()
            .filter_map(|s| s.end_time.as_deref())
            .max()
            .filter(|end| *end >= last.entered.as_str())
            .unwrap_or(&last.entered)
            .to_string();
    }
    out
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HistoryHeader {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub character_name: Option<String>,
    #[serde(default)]
    pub source_len: u64,
    #[serde(default)]
    pub source_mtime: i64,
}

impl HistoryHeader {
    pub fn read(history_file: &Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(history_file)?;
        serde_json::from_slice(&bytes).map_err(std::io::Error::other)
    }

    pub fn is_current(&self, log_meta: &std::fs::Metadata) -> bool {
        self.matches(log_meta.len(), mtime_secs(log_meta))
    }

    pub fn matches(&self, len: u64, mtime: i64) -> bool {
        self.version == HISTORY_VERSION && self.source_len == len && self.source_mtime == mtime
    }
}

pub fn mtime_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn history_file_name(log_filename: &str) -> String {
    let stem = log_filename.strip_suffix(".txt").unwrap_or(log_filename);
    format!("{stem}.json")
}

impl LogHistory {
    pub(super) fn character(&self) -> String {
        self.character_name.clone().unwrap_or_else(|| "Unknown".into())
    }

    pub(super) fn header(&self) -> HistoryHeader {
        HistoryHeader {
            version: self.version,
            character_name: None,
            source_len: self.source_len,
            source_mtime: self.source_mtime,
        }
    }

    pub fn relabel_player(&mut self, name: &str) {
        let Some(logged) = self.character_name.as_deref().filter(|l| *l != name) else {
            return;
        };
        let names = self
            .pulls
            .iter_mut()
            .flat_map(|p| {
                p.roster
                    .iter_mut()
                    .map(|l| &mut l.name)
                    .chain(p.deaths.iter_mut().map(|d| &mut d.name))
            })
            .chain(
                self.trash
                    .iter_mut()
                    .flat_map(|t| t.roster.iter_mut().map(|l| &mut l.name).chain(t.deaths.iter_mut())),
            );
        for n in names.filter(|n| n.as_str() == logged) {
            *n = name.to_string();
        }
        self.character_name = Some(name.to_string());
    }
}

pub fn history_file_for(log_filename: &str) -> std::io::Result<PathBuf> {
    Ok(history_dir()?.join(history_file_name(log_filename)))
}

#[derive(Deserialize)]
pub(crate) struct LegacyLogHistory {
    pub filename: String,
    #[serde(default)]
    pub path: Option<PathBuf>,
    pub character_name: Option<String>,
    pub started_at: Option<NaiveDateTime>,
    pub pulls: Vec<EncounterSummary>,
}

pub struct Loaded {
    pub history: LogHistory,
    pub legacy_parsely: Vec<(i64, String)>,
}

impl LogHistory {
    /// Of the log at `path`, as far as `engine` has read it. None for a path that is no file's
    pub fn of(engine: &Engine, path: &Path) -> Option<Self> {
        let player = engine.player();
        let confirmed = player.as_ref().filter(|_| engine.player_confirmed());
        let character = confirmed.map(|player| player.name.to_string());
        Self::from_summaries(
            path,
            character.filter(|name| !name.is_empty()),
            player.and_then(|player| engine.player_info(player.id)).map(Into::into),
            engine.fights(),
            engine.run_starts(),
            engine.visits(),
            engine.continuity(),
            engine.areas_seen(),
        )
    }

    /// Header taken from the log on disk now; a log still being written reads as stale until its next save.
    pub fn from_summaries(
        path: &Path,
        character_name: Option<String>,
        player: Option<WorkerPlayerDiscipline>,
        summaries: &[EncounterSummary],
        timer_starts: &[TimerStart],
        visits: &[InstanceVisit],
        continuity: LogContinuity,
        areas: &[AreaSeen],
    ) -> Option<Self> {
        let filename = path.file_name()?.to_str()?;
        let (source_len, source_mtime) = std::fs::metadata(path)
            .map(|m| (m.len(), mtime_secs(&m)))
            .unwrap_or((0, 0));
        Some(Self {
            version: HISTORY_VERSION,
            filename: filename.to_string(),
            path: Some(path.to_path_buf()),
            character_name,
            player,
            started_at: parse_log_filename(filename).map(|(_, dt)| dt),
            source_len,
            source_mtime,
            pulls: summaries
                .iter()
                .filter(|s| is_recordable(s))
                .map(PullRecord::from)
                .collect(),
            trash: trash_records(summaries),
            timer_starts: timer_starts.to_vec(),
            visits: close_open_visit(visits, summaries),
            continuity,
            areas: areas.to_vec(),
        })
    }

    /// Legacy files are converted in memory and reported as version 0 so the index marks them stale.
    pub fn load(history_file: &Path) -> std::io::Result<Loaded> {
        let bytes = std::fs::read(history_file)?;
        let header: HistoryHeader = serde_json::from_slice(&bytes).map_err(std::io::Error::other)?;
        if header.version >= 1 {
            let history = serde_json::from_slice(&bytes).map_err(std::io::Error::other)?;
            return Ok(Loaded {
                history,
                legacy_parsely: Vec::new(),
            });
        }
        let legacy: LegacyLogHistory = serde_json::from_slice(&bytes).map_err(std::io::Error::other)?;
        let pulls: Vec<PullRecord> = legacy.pulls.iter().map(PullRecord::from).collect();
        let legacy_parsely = legacy
            .pulls
            .iter()
            .zip(&pulls)
            .filter_map(|(s, r)| s.parsely_link.clone().map(|l| (r.start_ms, l)))
            .collect();
        Ok(Loaded {
            history: LogHistory {
                version: 0,
                filename: legacy.filename,
                path: legacy.path,
                character_name: legacy.character_name,
                player: None,
                started_at: legacy.started_at,
                source_len: 0,
                source_mtime: 0,
                pulls,
                trash: Vec::new(),
                timer_starts: Vec::new(),
                visits: Vec::new(),
                continuity: LogContinuity::default(),
                areas: Vec::new(),
            },
            legacy_parsely,
        })
    }

    pub(crate) fn log_path(&self, log_dir: &Path) -> PathBuf {
        self.path.clone().unwrap_or_else(|| log_dir.join(&self.filename))
    }

    pub(crate) fn file(&self) -> std::io::Result<PathBuf> {
        history_file_for(&self.filename)
    }

    /// A log with no recordable pulls still gets a file: the header is what marks it scanned.
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&self.file()?)
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::atomic_write::write_atomic(path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_save_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("combat_x.json");
        let history: LogHistory = serde_json::from_value(serde_json::json!({
            "version": HISTORY_VERSION,
            "filename": "combat_2026-09-29_02_20_23_294905.txt",
            "character_name": "Tester",
            "started_at": null,
            "source_len": 1234,
            "source_mtime": 1700000000,
            "pulls": []
        }))
        .unwrap();
        history.save_to(&path).unwrap();
        let loaded = LogHistory::load(&path).unwrap().history;
        assert_eq!(
            serde_json::to_value(&loaded).unwrap(),
            serde_json::to_value(&history).unwrap()
        );
        let header = HistoryHeader::read(&path).unwrap();
        assert!(header.matches(1234, 1700000000));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn open_visit_left_falls_back_to_last_combat_end() {
        let visit = |entered: &str, left: &str| InstanceVisit {
            entered: entered.into(),
            left: left.into(),
            ..Default::default()
        };
        let fight = |end: &str| EncounterSummary {
            end_time: Some(end.into()),
            ..Default::default()
        };
        let summaries = [fight("2026-11-27T20:30:00"), fight("2026-11-27T21:10:00")];
        let out = close_open_visit(
            &[
                visit("2026-11-27T19:00:00", "2026-11-27T19:50:00"),
                visit("2026-11-27T20:00:00", ""),
            ],
            &summaries,
        );
        assert_eq!(out[0].left, "2026-11-27T19:50:00");
        assert_eq!(out[1].left, "2026-11-27T21:10:00");
        let out = close_open_visit(&[visit("2026-11-27T22:00:00", "")], &summaries);
        assert_eq!(out[0].left, "2026-11-27T22:00:00");
    }
}
