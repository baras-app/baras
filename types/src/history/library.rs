//! Log library management: the automatic cleanup rules with their dry-run
//! plan, and the history store health line.

use serde::{Deserialize, Serialize};

/// Longest log or run note kept: a one-line summary, not a document.
pub const LOG_NOTE_MAX: usize = 140;

/// What kind of content a log holds, derived from the areas it visited and
/// the pulls recorded in it. A log usually carries several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentTag {
    MasterFlashpoint,
    VeteranFlashpoint,
    StoryOps,
    VeteranOps,
    MasterOps,
    Pvp,
    /// World and lair boss pulls (open-world areas carry no difficulty id,
    /// so this comes from the recorded pulls, not the area index)
    WorldBoss,
    Dummy,
    /// Open world, unknown difficulty
    Other,
    /// No areas visited and nothing recorded
    Empty,
}

impl ContentTag {
    /// The tags offered as filters and retention choices; `Other` and
    /// `Empty` exist only so classification always yields something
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

/// Automatic log housekeeping, run once the directory index is loaded at
/// startup and on demand from Log Management. Favorites and the live log are
/// never touched; logs holding retained content (`LibraryMeta::retain`) are
/// archived but never deleted. The delete-after rule also covers archives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogCleanup {
    /// Delete logs smaller than this many bytes (not from today); 0 = off
    #[serde(default = "default_small_log_bytes")]
    pub delete_smaller_than: u64,
    /// Archive logs whose date is older than this many days; None = off
    #[serde(default)]
    pub archive_after_days: Option<u32>,
    /// Delete logs whose date is older than this many days; None = off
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
    /// `YYYY-MM-DD`
    pub date: String,
    pub size: u64,
    pub content: Vec<ContentTag>,
}

/// Dry run of the cleanup rules: what would be archived and deleted right now.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CleanupPlan {
    pub archive: Vec<CleanupCandidate>,
    pub delete: Vec<CleanupCandidate>,
    pub archive_bytes: u64,
    pub delete_bytes: u64,
    /// Logs a delete rule matched but that hold retained content with no
    /// archive rule to fall back on, or that are not yet classified
    pub kept: u32,
    pub skipped_favorites: u32,
    pub skipped_live: u32,
}

impl CleanupPlan {
    pub fn is_empty(&self) -> bool {
        self.archive.is_empty() && self.delete.is_empty()
    }
}

/// What a cleanup run actually did.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CleanupReport {
    pub archived: u32,
    pub deleted: u32,
    pub bytes_freed: u64,
    /// Compressed size of what was archived
    pub bytes_archived: u64,
    pub failed: Vec<String>,
}

/// What a confirmed delete actually did.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeleteReport {
    pub deleted: u32,
    pub failed: Vec<String>,
    pub bytes_freed: u64,
}

/// What a confirmed archive actually did.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArchiveReport {
    pub archived: u32,
    pub failed: Vec<String>,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

/// What moving the archive to another folder did. `from` is the folder the
/// archives came from, so failures can be retried from it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArchiveMoveReport {
    pub from: String,
    pub moved: u32,
    /// Already present in the new folder: left in place, never overwritten
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}

/// History store health for the Library header and the re-scan button.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HistoryStatus {
    pub logs: u32,
    pub pulls: u32,
    /// History files older than the current store version or whose source
    /// log changed since they were written
    pub stale: u32,
    /// Logs in the directory with no history file yet
    #[serde(default)]
    pub unscanned: u32,
}

/// Where a log stands in the history store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStatus {
    /// Being tailed right now
    Live,
    /// History file current
    Indexed,
    /// History file from an older store version or older log bytes
    Stale,
    /// Never scanned (or scanned and found nothing recordable)
    NoHistory,
    /// Compressed into the archive directory; restore to open
    Archived,
    /// Archived, and its history is from an older store version
    ArchivedStale,
}

impl LogStatus {
    pub fn is_archived(self) -> bool {
        matches!(self, LogStatus::Archived | LogStatus::ArchivedStale)
    }
}

/// One log in the Library table: directory index + area cache + history
/// index + user metadata, joined in the service. Archived logs point at the
/// `.zst` file and report its compressed size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryRow {
    pub path: String,
    pub filename: String,
    /// `YYYY-MM-DD HH:MM` local
    pub date: String,
    pub character: Option<String>,
    /// Server the log was recorded on (from its pulls); empty when unknown
    #[serde(default)]
    pub server: String,
    /// Game patch live on the log's date; empty before 7.0
    #[serde(default)]
    pub game_version: String,
    pub size: u64,
    /// Archived rows only: the log's size before compression, when known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_size: Option<u64>,
    /// Area display names in visit order (e.g. "Dxun NiM 8")
    pub areas: Vec<String>,
    #[serde(default)]
    pub content: Vec<ContentTag>,
    pub pulls: u32,
    pub kills: u32,
    /// Every recorded pull is a training dummy parse
    pub dummy_only: bool,
    pub status: LogStatus,
    /// Loaded in the session right now, whether tailed live or opened as a
    /// historical log; pinned first and never deletable
    #[serde(default)]
    pub open: bool,
    pub favorite: bool,
    /// The user's own tags on this log
    pub tags: Vec<String>,
    /// Tags on runs recorded in this log (read-only here)
    #[serde(default)]
    pub run_tags: Vec<String>,
    /// One-line note, at most `LOG_NOTE_MAX` characters
    #[serde(default)]
    pub note: String,
    /// Whole-file Parsely link
    pub parsely: Option<String>,
    /// Pulls with their own Parsely link
    pub parsely_fights: u32,
    #[serde(default)]
    pub link: LogLink,
}

/// A log's place in a session split by a crash or disconnect.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogLink {
    /// Started mid-session, without the game's entry lines
    #[serde(default)]
    pub mid_start: bool,
    /// Filename of the earlier log this one picked up from
    #[serde(default)]
    pub resumed_from: Option<String>,
    /// Filename of the later log that picked up from this one
    #[serde(default)]
    pub continued_in: Option<String>,
}

impl LogLink {
    /// `(label, tooltip)` of each tag a log row shows: one for how it
    /// started, one for how it ended.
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
