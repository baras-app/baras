//! Cross-session pull history.
//!
//! Boss pulls and dummy parses are persisted as one JSON file per combat log
//! under `~/.config/baras/history/` (`store`), so the History tab can compare
//! pulls across nights without re-parsing logs. `index` holds compact rows
//! over every file; `meta` is the separate user-owned store (favorites, tags,
//! notes, Parsely links) that a re-parse never rewrites.

mod catalog;
mod dummy;
mod filter;
mod identity;
mod index;
mod lineage;
mod meta;
mod occurrence_line;
mod pvp;
mod recap;
mod record;
#[cfg(test)]
mod record_tests;
mod resume;
mod runs;
#[cfg(test)]
mod runs_tests;
mod store;
mod time;
mod trash;

use std::path::PathBuf;

use crate::encounter::PhaseType;
use crate::encounter::summary::EncounterSummary;

pub use baras_types::history::difficulty_parts;
pub use catalog::AreaCatalog;
pub use identity::Rename;
pub use index::{LogFacts, LogRef, PullIndex, RefreshReport};
pub(crate) use lineage::InstanceLineage;
pub use meta::LibraryMeta;
pub use record::PullRecord;
pub use resume::AreaResume;
pub use store::{HISTORY_VERSION, HistoryHeader, LogHistory, history_file_for, history_file_name, mtime_secs};
pub(crate) use time::iso_of;
pub use time::{now_iso, start_ms_of};
pub use trash::TrashRecord;

/// Tree group for training dummy parses (they have no boss or operation)
pub const DUMMY_GROUP: &str = "Training Dummy";

/// `~/.config/baras/history/` (created on demand)
pub fn history_dir() -> std::io::Result<PathBuf> {
    let dir = crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("history");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Boss pulls, training dummy parses, and PvP matches (every warzone match
/// and arena round; the index keeps those apart from boss pulls).
pub(crate) fn is_recordable(summary: &EncounterSummary) -> bool {
    match summary.encounter_type {
        PhaseType::DummyParse | PhaseType::PvP => true,
        _ => summary.boss_name.is_some(),
    }
}
