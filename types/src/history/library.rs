use serde::{Deserialize, Serialize};

/// Longest log or run note kept: a one-line summary, not a document.
pub const LOG_NOTE_MAX: usize = 140;

/// Derived from visited areas and recorded pulls; a log usually carries several
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentTag {
    MasterFlashpoint,
    VeteranFlashpoint,
    StoryOps,
    VeteranOps,
    MasterOps,
    Pvp,
    /// From recorded pulls: open-world areas carry no difficulty id
    WorldBoss,
    Dummy,
    Other,
    Empty,
}

impl ContentTag {
    /// `Other` and `Empty` exist only so classification always yields something
    pub const ALL: [ContentTag; 8] = [
        ContentTag::MasterOps,
        ContentTag::VeteranOps,
        ContentTag::StoryOps,
        ContentTag::MasterFlashpoint,
        ContentTag::VeteranFlashpoint,
        ContentTag::WorldBoss,
        ContentTag::Pvp,
        ContentTag::Dummy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ContentTag::MasterFlashpoint => "MM FP",
            ContentTag::VeteranFlashpoint => "VM FP",
            ContentTag::StoryOps => "SM Ops",
            ContentTag::VeteranOps => "VM Ops",
            ContentTag::MasterOps => "NiM Ops",
            ContentTag::Pvp => "PvP",
            ContentTag::WorldBoss => "World Boss",
            ContentTag::Dummy => "Dummy",
            ContentTag::Other => "Other",
            ContentTag::Empty => "Empty",
        }
    }
}

/// Favorites and the live log are never touched; retained content (`LibraryMeta::retain`) is archived, never deleted
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogCleanup {
    /// 0 = off; never today's logs
    #[serde(default = "default_small_log_bytes")]
    pub delete_smaller_than: u64,
    /// None = off
    #[serde(default)]
    pub archive_after_days: Option<u32>,
    /// None = off
    #[serde(default)]
    pub delete_after_days: Option<u32>,
}

fn default_small_log_bytes() -> u64 {
    1_048_576
}

impl Default for LogCleanup {
    fn default() -> Self {
        Self {
            delete_smaller_than: default_small_log_bytes(),
            archive_after_days: None,
            delete_after_days: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CleanupCandidate {
    pub path: String,
    pub filename: String,
    pub date: String,
    pub size: u64,
    pub content: Vec<ContentTag>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CleanupPlan {
    pub archive: Vec<CleanupCandidate>,
    pub delete: Vec<CleanupCandidate>,
    pub archive_bytes: u64,
    pub delete_bytes: u64,
    /// Hold retained content with no archive rule to fall back on, or not yet classified
    pub kept: u32,
    pub skipped_favorites: u32,
    pub skipped_live: u32,
}

impl CleanupPlan {
    pub fn is_empty(&self) -> bool {
        self.archive.is_empty() && self.delete.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CleanupReport {
    pub archived: u32,
    pub deleted: u32,
    pub bytes_freed: u64,
    /// Compressed size of what was archived
    pub bytes_archived: u64,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeleteReport {
    pub deleted: u32,
    pub failed: Vec<String>,
    pub bytes_freed: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArchiveReport {
    pub archived: u32,
    pub failed: Vec<String>,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

/// `from` is kept so failures can be retried from it
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArchiveMoveReport {
    pub from: String,
    pub moved: u32,
    /// Never overwritten
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HistoryStatus {
    pub logs: u32,
    pub pulls: u32,
    /// Older store version, or the source log changed since
    pub stale: u32,
    #[serde(default)]
    pub unscanned: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStatus {
    Live,
    Indexed,
    Stale,
    NoHistory,
    Archived,
    ArchivedStale,
}

impl LogStatus {
    pub fn is_archived(self) -> bool {
        matches!(self, LogStatus::Archived | LogStatus::ArchivedStale)
    }
}

/// Archived logs point at the `.zst` file and report its compressed size
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryRow {
    pub path: String,
    pub filename: String,
    /// Local time
    pub date: String,
    pub character: Option<String>,
    /// Empty when unknown
    #[serde(default)]
    pub server: String,
    /// Empty before 7.0
    #[serde(default)]
    pub game_version: String,
    pub size: u64,
    /// Before compression, when known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_size: Option<u64>,
    pub areas: Vec<String>,
    #[serde(default)]
    pub content: Vec<ContentTag>,
    pub pulls: u32,
    pub kills: u32,
    pub dummy_only: bool,
    pub status: LogStatus,
    /// Tailed live or opened; pinned first and never deletable
    #[serde(default)]
    pub open: bool,
    pub favorite: bool,
    pub tags: Vec<String>,
    #[serde(default)]
    pub run_tags: Vec<String>,
    /// At most `LOG_NOTE_MAX` characters
    #[serde(default)]
    pub note: String,
    pub parsely: Option<String>,
    pub parsely_fights: u32,
    #[serde(default)]
    pub link: LogLink,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogLink {
    #[serde(default)]
    pub mid_start: bool,
    #[serde(default)]
    pub resumed_from: Option<String>,
    #[serde(default)]
    pub continued_in: Option<String>,
}

impl LogLink {
    /// `(label, tooltip)`: one for how it started, one for how it ended
    pub fn tags(&self) -> Vec<(&'static str, String)> {
        let mut tags = Vec::new();
        if let Some(from) = &self.resumed_from {
            tags.push((
                "← D/C",
                format!(
                    "Resumed after a crash or disconnect: continues the log from {}",
                    log_time(from)
                ),
            ));
        } else if self.mid_start {
            tags.push((
                "D/C",
                "Started mid-session after a crash or disconnect; the earlier area and character could not be recovered"
                    .to_owned(),
            ));
        }
        if let Some(next) = &self.continued_in {
            tags.push((
                "D/C →",
                format!(
                    "Cut off by a crash or disconnect: continued in the log from {}",
                    log_time(next)
                ),
            ));
        }
        tags
    }
}

/// `combat_2026-11-16_02_12_42_771128.txt` -> `2026-11-16 02:12`
fn log_time(filename: &str) -> String {
    let stamp = filename.strip_prefix("combat_").unwrap_or(filename);
    match (stamp.get(..10), stamp.get(11..13), stamp.get(14..16)) {
        (Some(date), Some(h), Some(m)) => format!("{date} {h}:{m}"),
        _ => filename.to_owned(),
    }
}
