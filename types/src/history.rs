//! Only these compact rows and aggregates cross IPC; the backend keeps the full per-log summaries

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenOutcome {
    Parsing,
    AlreadyParsing,
    AlreadyOpen,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullRow {
    pub filename: String,
    /// Only when the file still exists on disk
    pub path: Option<String>,
    /// Compressed in the archive; restoring brings the path back
    #[serde(default)]
    pub archived: bool,
    pub encounter_id: u64,
    /// Stable pull key within the log (combat start, ms); see `PullRecord`
    pub start_ms: i64,
    pub character: String,
    pub timestamp: String,
    pub operation: String,
    /// 0 in files written before it was recorded
    #[serde(default)]
    pub area_id: i64,
    /// Empty when unknown
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub game_version: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// `PullMeta::excluded`; set at query time
    #[serde(default)]
    pub hidden: bool,
    pub boss: String,
    pub difficulty: String,
    pub success: bool,
    pub duration_seconds: i64,
    pub is_operation: bool,
    #[serde(default)]
    pub is_flashpoint: bool,
    pub discipline: Option<String>,
    /// 8.0+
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
    pub end_reason: PullEnd,
    /// Only when exactly one boss NPC was tracked
    pub boss_hp_pct: Option<f32>,
    pub phase: Option<String>,
    pub deaths: u16,
    #[serde(default)]
    pub my_deaths: u16,
    pub raid_size: u8,
    pub partial: bool,
    #[serde(default)]
    pub challenges: Vec<PullChallenge>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossNode {
    pub operation: String,
    pub boss: String,
    pub pulls: u32,
    pub kills: u32,
    /// Neither = other (world bosses, dummies)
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
    #[serde(default)]
    pub operation_name: Option<String>,
    /// Pulls per difficulty, in `TIERS` order
    #[serde(default)]
    pub tier_pulls: [u32; 3],
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullHistoryOverview {
    /// Unfiltered
    pub characters: Vec<String>,
    pub disciplines: Vec<String>,
    /// Sorted by operation then boss; training dummy parses last
    pub bosses: Vec<BossNode>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
}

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

pub fn class_mirror(name: &str) -> Option<(&'static str, &'static str)> {
    CLASS_MIRRORS.iter().copied().find(|(i, r)| *i == name || *r == name)
}

pub fn discipline_mirror(name: &str) -> Option<(&'static str, &'static str)> {
    DISCIPLINE_MIRRORS
        .iter()
        .copied()
        .find(|(i, r)| *i == name || *r == name)
}

/// Empty strings mean "any"
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PullFilter {
    /// Empty = any
    #[serde(default)]
    pub characters: Vec<String>,
    /// "Tank" | "Healer" | "Dps"
    pub role: String,
    /// Picking a mirror pair adds both. Empty = any
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// "Story" | "Veteran" | "Master"
    pub tier: String,
    /// "8" | "16"
    #[serde(default)]
    pub group_size: String,
    /// Boss Statistics always lists them. Seeded from and saved to `AppConfig`
    #[serde(default)]
    pub flashpoints: bool,
    /// 0 = off. Seeded from and saved to `AppConfig`
    #[serde(default)]
    pub min_pull_secs: u32,
    pub kills_only: bool,
    /// Inclusive day bounds as `YYYY-MM-DD`; empty = open-ended
    pub date_from: String,
    pub date_to: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Empty = any
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    /// No patch picked means the live one (`live_patches`). Off for internal lifetime queries
    #[serde(default)]
    pub live_patch: bool,
    #[serde(default)]
    pub timed_only: bool,
    #[serde(default)]
    pub show_hidden: bool,
}

/// Every patch of the newest major: minor patches compare well enough, a new major does not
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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PullSortKey {
    #[default]
    Date,
    Duration,
    Dps,
    Hps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistorySubTab {
    #[default]
    Overview,
    Operations,
    Library,
    Pvp,
    Dummy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BossStatTab {
    #[default]
    Disciplines,
    Challenges,
    Pulls,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryState {
    pub filter: PullFilter,
    pub selected: Option<(String, String)>,
    pub expanded: HashSet<String>,
    pub boss_search: String,
    pub sort_key: PullSortKey,
    pub sort_desc: bool,
    pub stat_tab: BossStatTab,
    /// (filename, first pull start_ms)
    pub selected_run: Option<(String, i64)>,
    pub run_area: Option<String>,
    pub run_search: String,
    pub library_search: String,
    /// Empty = any
    pub library_tags: Vec<ContentTag>,
    pub library_kills: bool,
    pub library_favorites: bool,
    pub sidebar_collapsed: bool,
    /// Seeded from `AppConfig`
    pub pvp_full_only: bool,
    /// Seeded from `AppConfig`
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

/// One JSON per stdout line, relayed to the History tab as Tauri events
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
        #[serde(default)]
        cancelled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CleanupEvent {
    Progress { current: u32, total: u32, file: String },
    Done { report: CleanupReport },
}
