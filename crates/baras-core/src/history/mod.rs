//! Boss pulls and dummy parses are persisted as one JSON file per combat log
//! under `~/.config/baras/history/` (`store`), so the History tab can compare
//! pulls across nights without re-parsing logs. `index` holds compact rows
//! over every file and answers the History views; `runs` stitches those rows
//! into operation runs on every query; `meta` is the separate user-owned
//! store (favorites, tags, notes, Parsely links) that a re-parse never
//! rewrites.

#[cfg(test)]
mod answers_dump;
mod catalog;
mod index;
mod meta;
mod resume;
mod runs;
mod store;
mod time;

use std::path::PathBuf;

use baras_engine::encounter::PhaseType;
use baras_engine::encounter::summary::FinishedFight;

pub use baras_types::history::difficulty_parts;
pub use catalog::AreaCatalog;
pub use index::{LogFacts, LogRef, PullIndex, RefreshReport, Rename};
pub use meta::LibraryMeta;
pub use resume::{area_resume_for, entry_before};
pub use store::{
    HISTORY_VERSION, HistoryHeader, LogHistory, PullRecord, TrashRecord, history_file_for, history_file_name,
    mtime_secs,
};
pub(crate) use time::iso_of;
pub use time::{now_iso, start_ms, start_ms_of};

pub const DUMMY_GROUP: &str = "Training Dummy";

pub fn history_dir() -> std::io::Result<PathBuf> {
    let dir = crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("history");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub(crate) fn is_recordable(fight: &FinishedFight) -> bool {
    match fight.kind {
        PhaseType::DummyParse | PhaseType::PvP => true,
        _ => fight.boss_name.is_some(),
    }
}
