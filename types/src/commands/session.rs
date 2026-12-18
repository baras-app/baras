//! Session, log file and changelog shapes

use serde::{Deserialize, Serialize};

/// Area visit info for display in file browser
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaVisitInfo {
    /// Display string: "AreaName Difficulty" (e.g., "Dxun NiM 8")
    pub display: String,
    /// Raw area name
    pub area_name: String,
    /// Difficulty string (may be empty)
    pub difficulty: String,
    /// Badge tier derived from the area and difficulty IDs
    /// ("arena"/"warzone"/"fp"/"nim"/"hm"/"sm"), language-independent; None
    /// for anything else
    #[serde(default)]
    pub difficulty_tier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogFileInfo {
    pub path: String,
    pub display_name: String,
    pub character_name: Option<String>,
    pub date: String,
    /// Day of week (e.g., "Sunday")
    #[serde(default)]
    pub day_of_week: String,
    pub is_empty: bool,
    pub file_size: u64,
    /// Areas/operations visited in this file (None if not yet indexed)
    pub areas: Option<Vec<AreaVisitInfo>>,
    /// Saved Parsely link from a previous upload
    #[serde(default)]
    pub parsely: Option<String>,
    #[serde(default)]
    pub link: crate::history::LogLink,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SessionInfo {
    pub player_name: Option<String>,
    pub player_class: Option<String>,
    pub player_discipline: Option<String>,
    /// Discipline icon filename (e.g., "medicine.png") for display
    #[serde(default)]
    pub class_icon: Option<String>,
    /// Role icon filename (e.g., "icon_heal.png") for display
    #[serde(default)]
    pub role_icon: Option<String>,
    pub area_name: Option<String>,
    pub in_combat: bool,
    pub encounter_count: usize,
    /// Session start from the log filename, `%Y-%m-%dT%H:%M:%S` local time
    /// (the frontend formats it in the user's clock setting)
    pub session_start: Option<String>,
    /// Session end for historical sessions, same format as `session_start`
    pub session_end: Option<String>,
    /// Duration formatted as short form (e.g., "47m" or "1h 23m") — always computed
    pub duration_formatted: Option<String>,
    /// True if the log file's last event is older than 30 minutes (no active session)
    #[serde(default)]
    pub stale_session: bool,
    /// True if this log file contains events from multiple characters (corrupted)
    #[serde(default)]
    pub character_mismatch: bool,
    /// True if the log file started without an AreaEntered event
    #[serde(default)]
    pub missing_area: bool,
    /// `missing_area`, and engaging an NPC can still restore the previous
    /// log's area and player (see `AreaResume`)
    #[serde(default)]
    pub area_resume_pending: bool,
}

/// Rendered changelog; `should_show` is set when there are unseen versions.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ChangelogResponse {
    /// No version was ever viewed: a new install, which skips the release notes
    #[serde(default)]
    pub first_run: bool,
    pub should_show: bool,
    pub html: Option<String>,
    pub version: String,
}
