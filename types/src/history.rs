//! Cross-session pull history types served to the History tab.
//!
//! The backend keeps the full per-log summaries; only these compact rows and
//! aggregates cross IPC.

mod compare;
mod dummy;
mod library;
mod meta;
mod patches;
mod progress;
mod pull_challenge;
mod pvp;
mod runs;
mod totals;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

pub use dummy::DummyRow;
pub use library::{
    ArchiveMoveReport, ArchiveReport, CleanupCandidate, CleanupPlan, CleanupReport, ContentTag, DeleteReport,
    HistoryStatus, LOG_NOTE_MAX, LibraryRow, LogCleanup, LogLink, LogStatus,
};
pub use meta::{LogMeta, ParselyUpload, PullMeta};
pub use patches::PATCHES;
pub use progress::{BossHpRecord, PhaseRef, PullDeath, PullEnd, PullProgress};
pub use pull_challenge::{BestOccurrence, PullChallenge, challenge_is_neutral};
pub use pvp::{PvpMatchRow, PvpPlayer, PvpRound, PvpStats};
pub use runs::{
    AreaSeen, InstanceVisit, LogContinuity, NPC_COUNTER_SPAN, PlayerSpec, RunBoss, RunDetail, RunLink, RunList,
    RunMeta, RunPlayer, RunSummary, RunTimer, TIERS, TimerStart, TrashFight, difficulty_parts, iso_to_ms,
    short_difficulty,
};
pub use totals::Totals;

/// What opening a log from the History tab did
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenOutcome {
    /// Queued a parse; `FileLoaded` follows
    Parsing,
    /// That log is already being parsed
    AlreadyParsing,
    /// The pull's log is already loaded: the encounter was selected without a parse
    AlreadyOpen,
}

/// One recorded pull, reduced to what the History table shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullRow {
    pub filename: String,
    /// Log path, present only when the file still exists on disk
    pub path: Option<String>,
    /// No path because the log is compressed in the archive; restoring it
    /// brings the path back
    #[serde(default)]
    pub archived: bool,
    pub encounter_id: u64,
    /// Stable pull key within the log (combat start, ms); see `PullRecord`
    pub start_ms: i64,
    pub character: String,
    /// ISO 8601 start time
    pub timestamp: String,
    pub operation: String,
    /// Definition area id; 0 in files written before it was recorded
    #[serde(default)]
    pub area_id: i64,
    /// Server display name ("Star Forge"); empty when unknown
    #[serde(default)]
    pub server: String,
    /// Patch live on the pull's date ("7.9"), from the date table
    #[serde(default)]
    pub game_version: String,
    /// Tags of the operation run this pull belongs to
    #[serde(default)]
    pub tags: Vec<String>,
    /// The user hid this pull (`PullMeta::excluded`); set at query time
    #[serde(default)]
    pub hidden: bool,
    pub boss: String,
    pub difficulty: String,
    pub success: bool,
    pub duration_seconds: i64,
    /// Raid content (operations); false for flashpoints, world bosses, dummies
    pub is_operation: bool,
    #[serde(default)]
    pub is_flashpoint: bool,
    // Logging character's own numbers on this pull
    pub discipline: Option<String>,
    /// Item rating logged at the pull's start (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    /// "Tank" | "Healer" | "Dps"
    pub role: Option<String>,
    pub role_icon: Option<String>,
    /// Discipline icon filename, resolved by the frontend's icon registry
    pub discipline_icon: Option<String>,
    pub dps: Option<i64>,
    pub hps: Option<i64>,
    #[serde(default)]
    pub ehps: Option<i64>,
    /// Parsely link: this fight's own upload, else the whole log's
    #[serde(default)]
    pub parsely: Option<String>,
    // Pull progress
    pub end_reason: PullEnd,
    /// Lowest boss HP %, only when exactly one boss NPC was tracked (multi-boss
    /// fights have no single honest number yet)
    pub boss_hp_pct: Option<f32>,
    /// Furthest phase name reached
    pub phase: Option<String>,
    pub deaths: u16,
    /// Logging character's own deaths
    #[serde(default)]
    pub my_deaths: u16,
    pub raid_size: u8,
    pub partial: bool,
    /// Logging character's own challenge values
    #[serde(default)]
    pub challenges: Vec<PullChallenge>,
}

/// Pull/kill counts for one boss, used to build the operation → boss tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossNode {
    pub operation: String,
    pub boss: String,
    pub pulls: u32,
    pub kills: u32,
    /// Content kind, as on `PullRow`; neither = other (world bosses, dummies)
    #[serde(default)]
    pub is_operation: bool,
    #[serde(default)]
    pub is_flashpoint: bool,
    /// World boss in a lair area (an operation by content kind)
    #[serde(default)]
    pub is_lair: bool,
    /// Uprising area (a flashpoint by content kind)
    #[serde(default)]
    pub is_uprising: bool,
    /// Release order among operations and lairs; `None` for anything else
    #[serde(default)]
    pub release: Option<u16>,
    /// Operation name for an operation area ("Terror From Beyond" for Asation)
    #[serde(default)]
    pub operation_name: Option<String>,
    /// Pulls per difficulty, in `TIERS` order
    #[serde(default)]
    pub tier_pulls: [u32; 3],
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullHistoryOverview {
    /// Every character with recorded pulls (unfiltered)
    pub characters: Vec<String>,
    /// Every discipline the logging characters have played (unfiltered)
    pub disciplines: Vec<String>,
    /// Sorted by operation then boss; training dummy parses last
    pub bosses: Vec<BossNode>,
    /// Every run tag in use (unfiltered), for the toolbar
    #[serde(default)]
    pub tags: Vec<String>,
    /// Servers and patches seen in any pull (unfiltered)
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
}

/// Imperial and Republic discipline names that play the same, as logged
pub const DISCIPLINE_MIRRORS: [(&str, &str); 24] = [
    ("Lightning", "Telekinetics"),
    ("Madness", "Balance"),
    ("Corruption", "Seer"),
    ("Hatred", "Serenity"),
    ("Darkness", "Kinetic Combat"),
    ("Deception", "Infiltration"),
    ("Vengeance", "Vigilance"),
    ("Immortal", "Defense"),
    ("Rage", "Focus"),
    ("Annihilation", "Watchman"),
    ("Carnage", "Combat"),
    ("Fury", "Concentration"),
    ("Arsenal", "Gunnery"),
    ("Innovative Ordnance", "Assault Specialist"),
    ("Bodyguard", "Combat Medic"),
    ("Shield Tech", "Shield Specialist"),
    ("Pyrotech", "Plasmatech"),
    ("Advanced Prototype", "Tactics"),
    ("Concealment", "Scrapper"),
    ("Lethality", "Ruffian"),
    ("Medicine", "Sawbones"),
    ("Marksmanship", "Sharpshooter"),
    ("Engineering", "Saboteur"),
    ("Virulence", "Dirty Fighting"),
];

/// Imperial and Republic advanced classes that play the same
pub const CLASS_MIRRORS: [(&str, &str); 8] = [
    ("Sorcerer", "Sage"),
    ("Assassin", "Shadow"),
    ("Juggernaut", "Guardian"),
    ("Marauder", "Sentinel"),
    ("Mercenary", "Commando"),
    ("Powertech", "Vanguard"),
    ("Operative", "Scoundrel"),
    ("Sniper", "Gunslinger"),
];

/// The mirror pair an advanced class belongs to, as (Imperial, Republic)
pub fn class_mirror(name: &str) -> Option<(&'static str, &'static str)> {
    CLASS_MIRRORS.iter().copied().find(|(i, r)| *i == name || *r == name)
}

/// The mirror pair a discipline belongs to, as (Imperial, Republic)
pub fn discipline_mirror(name: &str) -> Option<(&'static str, &'static str)> {
    DISCIPLINE_MIRRORS
        .iter()
        .copied()
        .find(|(i, r)| *i == name || *r == name)
}

/// Row filter applied server-side to both the tree and the pull list.
/// Empty strings mean "any".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PullFilter {
    /// Logging characters to keep; empty = any
    #[serde(default)]
    pub characters: Vec<String>,
    /// "Tank" | "Healer" | "Dps"
    pub role: String,
    /// Discipline names to keep; picking a mirror pair adds both. Empty = any
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// "Story" | "Veteran" | "Master"
    pub tier: String,
    /// "8" | "16"
    #[serde(default)]
    pub group_size: String,
    /// Flashpoint runs alongside operations in Raid Summaries (Boss Statistics
    /// always lists them). Seeded from and saved to `AppConfig`
    #[serde(default)]
    pub flashpoints: bool,
    /// Boss Statistics: pulls shorter than this are left out (0 = off).
    /// Seeded from and saved to `AppConfig`
    #[serde(default)]
    pub min_pull_secs: u32,
    pub kills_only: bool,
    /// Inclusive day bounds as `YYYY-MM-DD`; empty = open-ended
    pub date_from: String,
    pub date_to: String,
    /// Only pulls / runs carrying any of these run tags
    #[serde(default)]
    pub tags: Vec<String>,
    /// Server display names and patches, as shown on rows; empty = any
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    /// No patch picked means the live one (see `live_patches`), not any.
    /// Seeded from `AppConfig::history_live_patch`; off for internal lifetime queries
    #[serde(default)]
    pub live_patch: bool,
    /// Raid Summaries: only runs cleared within the area's time limit
    #[serde(default)]
    pub timed_only: bool,
    /// Raid Summaries: list runs the user hid
    #[serde(default)]
    pub show_hidden: bool,
}

/// The live patch as a filter: every patch of the newest major among `versions`.
/// Minor patches compare well enough to count together; a new major does not.
pub fn live_patches<'a>(versions: impl Iterator<Item = &'a str>) -> Vec<String> {
    let major = |v: &str| v.split('.').next().and_then(|m| m.parse::<u32>().ok());
    let mut seen: Vec<&str> = versions.filter(|v| major(v).is_some()).collect();
    seen.sort_unstable();
    seen.dedup();
    let newest = seen.iter().filter_map(|v| major(v)).max();
    seen.into_iter()
        .filter(|v| major(v) == newest)
        .map(str::to_string)
        .collect()
}

/// Multi-select filter test: an empty pick list keeps everything
pub fn keeps(picked: &[String], value: &str) -> bool {
    picked.is_empty() || picked.iter().any(|p| p == value)
}

/// Column the History pull table is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PullSortKey {
    #[default]
    Date,
    Duration,
    Dps,
    Hps,
}

/// The history views, each its own main tab (see `MainTab::history_view`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistorySubTab {
    #[default]
    Overview,
    Operations,
    Library,
    Pvp,
    Dummy,
}

/// Boss Statistics: the section under the charts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BossStatTab {
    #[default]
    Disciplines,
    Challenges,
    Pulls,
}

/// History tab selections kept across tab switches (see `UiSessionState`).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryState {
    pub filter: PullFilter,
    /// Selected (operation, boss)
    pub selected: Option<(String, String)>,
    /// Operation sections the user has opened in the sidebar tree
    pub expanded: HashSet<String>,
    /// Sidebar boss/operation name filter
    pub boss_search: String,
    pub sort_key: PullSortKey,
    pub sort_desc: bool,
    /// Boss Statistics: the section open under the charts, kept across bosses
    pub stat_tab: BossStatTab,
    /// Operations rail selection: (filename, first pull start_ms)
    pub selected_run: Option<(String, i64)>,
    /// Operations rail: the area whose run table is open, and the search box
    pub run_area: Option<String>,
    pub run_search: String,
    /// Library filters
    pub library_search: String,
    /// Content tags to keep (any of); empty = any
    pub library_tags: Vec<ContentTag>,
    pub library_kills: bool,
    pub library_favorites: bool,
    /// Boss Statistics and Raid Summaries: the selection sidebar is folded
    /// to its toggle
    pub sidebar_collapsed: bool,
    /// PvP Statistics: only decided arena matches (seeded from `AppConfig`)
    pub pvp_full_only: bool,
    /// PvP Statistics: warzones shorter than this are left out (seeded from `AppConfig`)
    pub pvp_min_secs: u32,
}

impl Default for HistoryState {
    fn default() -> Self {
        Self {
            filter: PullFilter {
                live_patch: true,
                ..Default::default()
            },
            selected: None,
            expanded: HashSet::new(),
            boss_search: String::new(),
            sort_key: PullSortKey::Date,
            sort_desc: true,
            stat_tab: BossStatTab::Disciplines,
            selected_run: None,
            run_area: None,
            run_search: String::new(),
            library_search: String::new(),
            library_tags: Vec::new(),
            library_kills: false,
            library_favorites: false,
            sidebar_collapsed: false,
            pvp_full_only: false,
            pvp_min_secs: 0,
        }
    }
}

/// Progress lines emitted by `baras-parse-worker --backfill` (one JSON per
/// line on stdout) and relayed to the History tab as Tauri events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum BackfillEvent {
    Progress {
        current: u32,
        total: u32,
        file: String,
        pulls: u32,
        /// History was already current for this log; no worker was spawned
        #[serde(default)]
        skipped: bool,
    },
    Done {
        pulls: u32,
        logs: u32,
        failed: u32,
        scanned: u32,
        #[serde(default)]
        skipped: u32,
        elapsed_secs: f32,
        /// Stopped by the user before every log was scanned
        #[serde(default)]
        cancelled: bool,
    },
}

/// Progress of a cleanup run (startup or "Run cleanup now") on the
/// `log-cleanup` event: one `Progress` per file, then `Done`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CleanupEvent {
    Progress { current: u32, total: u32, file: String },
    Done { report: CleanupReport },
}
