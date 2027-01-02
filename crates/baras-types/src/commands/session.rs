use serde::{Deserialize, Serialize};

/// Payload of the `session-updated` event: a bare variant name on the wire
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionEvent {
    CombatStarted,
    CombatEnded,
    AreaChanged,
    PlayerInitialized,
    FileLoaded,
    TailingModeChanged,
    /// The log folder is watched, or no longer, or has another `FolderProblem`
    WatcherChanged,
}

/// Why no logs are read from the log folder
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderProblem {
    Missing,
    /// The player did not allow it, or macOS did not ask
    BlockedByMacos,
    /// In the words of the system
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaVisitInfo {
    pub display: String,
    pub area_name: String,
    pub difficulty: String,
    /// "arena"/"warzone"/"fp"/"nim"/"hm"/"sm"
    #[serde(default)]
    pub difficulty_tier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogFileInfo {
    pub path: String,
    pub display_name: String,
    pub character_name: Option<String>,
    pub date: String,
    #[serde(default)]
    pub day_of_week: String,
    pub is_empty: bool,
    pub file_size: u64,
    /// Not on this Mac and so not read: that would download it
    #[serde(default)]
    pub in_cloud: bool,
    /// None if not yet indexed
    pub areas: Option<Vec<AreaVisitInfo>>,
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
    #[serde(default)]
    pub class_icon: Option<String>,
    #[serde(default)]
    pub role_icon: Option<String>,
    pub area_name: Option<String>,
    pub in_combat: bool,
    pub encounter_count: usize,
    /// Local `%Y-%m-%dT%H:%M:%S` from the log filename; the frontend formats it
    pub session_start: Option<String>,
    pub session_end: Option<String>,
    pub duration_formatted: Option<String>,
    /// Last event older than 30 minutes
    #[serde(default)]
    pub stale_session: bool,
    /// Events from multiple characters (corrupted)
    #[serde(default)]
    pub character_mismatch: bool,
    #[serde(default)]
    pub missing_area: bool,
    /// Engaging an NPC can still restore the previous log's area and player (see `AreaResume`)
    #[serde(default)]
    pub area_resume_pending: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ChangelogResponse {
    /// A new install, which skips the release notes
    #[serde(default)]
    pub first_run: bool,
    pub should_show: bool,
    pub html: Option<String>,
    pub version: String,
}

#[cfg(test)]
mod tests {
    use super::SessionEvent;

    /// The Data Explorer still matches the raw payload string
    #[test]
    fn session_event_is_a_bare_name_on_the_wire() {
        assert_eq!(
            serde_json::to_string(&SessionEvent::CombatStarted).unwrap(),
            "\"CombatStarted\""
        );
    }
}
