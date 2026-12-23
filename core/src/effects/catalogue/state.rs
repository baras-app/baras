//! The user's talent picks and the last log scan (`{config}/definitions/catalogue.toml`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{CATALOGUE_VERSION, LogScan, MoveRecord};
use crate::game_data::Discipline;

/// Latest log sighting of a pick in one row
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RowEvidence {
    pub talent: String,
    /// Local time of the last matching line
    pub seen: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CatalogueState {
    #[serde(default)]
    pub version: u32,
    /// Manual picks: discipline → level → talent id
    #[serde(default)]
    pub picks: BTreeMap<String, BTreeMap<String, String>>,
    /// Log evidence: discipline → level → latest sighting
    #[serde(default)]
    pub detected: BTreeMap<String, BTreeMap<String, RowEvidence>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scanned_at: Option<String>,
    #[serde(default)]
    pub scanned_files: u32,
    /// Effects moved to catalogue entries, kept so a move can be undone
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<MoveRecord>,
    /// Effects the user chose to keep as they are: not offered again
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub kept: BTreeSet<String>,
}

/// Stable table key for a discipline (enum name, no spaces)
pub fn disc_key(d: Discipline) -> String {
    format!("{d:?}")
}

impl CatalogueState {
    pub fn default_path() -> Option<PathBuf> {
        crate::paths::definitions_dir().map(|p| p.join("catalogue.toml"))
    }

    /// Only a missing file is empty. Callers must not save over a file they cannot load.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Cannot read catalogue state {}: {e}", path.display())),
        };
        let state: Self =
            toml::from_str(&text).map_err(|e| format!("Invalid catalogue state {}: {e}", path.display()))?;
        if state.version != CATALOGUE_VERSION {
            return Err(format!(
                "Unsupported catalogue state version {} in {} (expected {CATALOGUE_VERSION})",
                state.version,
                path.display(),
            ));
        }
        Ok(state)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = self.clone();
        out.version = CATALOGUE_VERSION;
        let text = toml::to_string_pretty(&out).map_err(|e| e.to_string())?;
        crate::atomic_write::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn pick(&self, d: Discipline, level: u8) -> Option<&str> {
        self.picks
            .get(&disc_key(d))?
            .get(&level.to_string())
            .map(String::as_str)
    }

    /// Set or clear (None) a manual pick
    pub fn set_pick(&mut self, d: Discipline, level: u8, talent: Option<String>) {
        let rows = self.picks.entry(disc_key(d)).or_default();
        match talent {
            Some(t) => {
                rows.insert(level.to_string(), t);
            }
            None => {
                rows.remove(&level.to_string());
            }
        }
        if rows.is_empty() {
            self.picks.remove(&disc_key(d));
        }
    }

    pub fn evidence(&self, d: Discipline, level: u8) -> Option<&RowEvidence> {
        self.detected.get(&disc_key(d))?.get(&level.to_string())
    }

    /// Merge a scan into the latest state. Manual picks are independent of log evidence.
    pub fn merge_evidence(&mut self, scanned: Self, scan: &mut LogScan) {
        scan.updated = 0;
        scan.rows = 0;
        for (discipline, sightings) in scanned.detected {
            let rows = self.detected.entry(discipline).or_default();
            for (level, sighting) in sightings {
                let old = rows.get(&level);
                if old.is_some_and(|o| o.seen > sighting.seen || o == &sighting) {
                    continue;
                }
                scan.updated += 1;
                if old.is_none_or(|o| o.talent != sighting.talent) {
                    scan.rows += 1;
                }
                rows.insert(level, sighting);
            }
        }
    }
}
