//! Log-derived facts are computed per query; what logs can't know lives in `CharacterRecord` (characters.json)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const CLASSES: &[&str] = &[
    "Sorcerer",
    "Assassin",
    "Juggernaut",
    "Marauder",
    "Mercenary",
    "Powertech",
    "Operative",
    "Sniper",
    "Sage",
    "Shadow",
    "Guardian",
    "Sentinel",
    "Commando",
    "Vanguard",
    "Scoundrel",
    "Gunslinger",
];

/// A character holds up to three
pub const CREW_SKILLS: &[&str] = &[
    "Armormech",
    "Armstech",
    "Artifice",
    "Biochem",
    "Cybertech",
    "Synthweaving",
    "Archaeology",
    "Bioanalysis",
    "Scavenging",
    "Slicing",
    "Diplomacy",
    "Investigation",
    "Treasure Hunting",
    "Underworld Trading",
];

pub const MAX_CLASSES: usize = 2;
pub const MAX_CREW_SKILLS: usize = 3;
pub const CHARACTER_NOTE_MAX: usize = 500;

/// Tuesday 12:00 UTC (6 AM Central); the hour is user-adjustable
pub const DEFAULT_RESET_HOUR_UTC: u8 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Faction {
    #[default]
    Unknown,
    Republic,
    Empire,
}

impl Faction {
    pub fn label(self) -> &'static str {
        match self {
            Faction::Unknown => "—",
            Faction::Republic => "Republic",
            Faction::Empire => "Empire",
        }
    }
}

/// Server is the display name ("Star Forge"), empty when unknown
pub fn character_key(name: &str, server: &str) -> String {
    format!("{name}@{server}")
}

/// Treated as a kill of the final boss at `marked_ms`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManualLock {
    pub operation: String,
    #[serde(default)]
    pub area_id: i64,
    /// "Story" | "Veteran" | "Master"
    pub tier: String,
    /// UTC epoch ms
    pub marked_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CharacterRecord {
    pub name: String,
    #[serde(default)]
    pub server: String,
    /// Empty = whatever the logs show
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crew_skills: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub guild: String,
    /// Combat styles cross factions, so logs cannot tell
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<Faction>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_locks: Vec<ManualLock>,
    /// By operation area id: positive for off-log timed clears, negative discounts logged ones
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timers: BTreeMap<i64, i32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub geared: BTreeSet<String>,
    /// UTC epoch ms of the last conquest tick; counts until the next weekly reset
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conquest_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimerCount {
    pub area_id: i64,
    pub logged: u32,
    pub manual: i32,
}

impl TimerCount {
    pub fn total(&self) -> u32 {
        self.logged.saturating_add_signed(self.manual)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IconLabel {
    pub name: String,
    pub icon: String,
}

/// 8.0+
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisciplineRating {
    pub item_rating: u16,
    pub discipline: String,
    pub date: String,
}

/// 8 and 16 player share a lockout
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lockout {
    pub operation: String,
    pub area_id: i64,
    /// "Story" | "Veteran" | "Master" | ""
    pub tier: String,
    /// A kill locks every boss before it
    pub locked: Vec<String>,
    /// 0 when the area is unknown
    pub total: u8,
    /// UTC epoch ms
    pub expires_ms: i64,
    pub manual: bool,
}

impl Lockout {
    pub fn is_full(&self) -> bool {
        self.total > 0 && self.locked.len() >= self.total as usize
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CharacterRow {
    pub key: String,
    pub name: String,
    pub server: String,
    pub faction: Faction,
    pub classes: Vec<IconLabel>,
    /// Classes came from the logs rather than the record
    pub classes_auto: bool,
    pub roles: Vec<IconLabel>,
    #[serde(default)]
    pub disciplines: Vec<Vec<IconLabel>>,
    #[serde(default)]
    pub geared: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<DisciplineRating>,
    /// Lowest level the highest logged item rating allows
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_level: Option<u8>,
    #[serde(default)]
    pub geared_roles: BTreeSet<String>,
    #[serde(default)]
    pub conquest_done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conquest_ms: Option<i64>,
    pub crew_skills: Vec<String>,
    pub guild: String,
    pub note: String,
    /// Empty when never logged
    pub last_seen: String,
    pub lockouts: Vec<Lockout>,
    #[serde(default)]
    pub timers: Vec<TimerCount>,
    /// Not just discovered from logs
    pub saved: bool,
    pub hidden: bool,
}

/// One per area; the name is the one most of its pulls used (clients log localized area names)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationRef {
    pub name: String,
    pub area_id: i64,
    /// Only set on `timer_operations`
    #[serde(default)]
    pub timer_title: Option<String>,
    /// Empty when the area has no definition
    #[serde(default)]
    pub tiers: Vec<TierBosses>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TierBosses {
    /// "Story" | "Veteran" | "Master"
    pub tier: String,
    pub bosses: Vec<String>,
}

/// Area id when known, else the localized name
pub fn operation_key(area_id: i64, name: &str) -> String {
    if area_id != 0 {
        area_id.to_string()
    } else {
        name.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CharacterRoster {
    pub rows: Vec<CharacterRow>,
    #[serde(default)]
    pub class_disciplines: BTreeMap<String, Vec<IconLabel>>,
    pub servers: Vec<String>,
    pub operations: Vec<OperationRef>,
    #[serde(default)]
    pub timer_operations: Vec<OperationRef>,
    pub reset_hour_utc: u8,
    pub next_weekly_reset_ms: i64,
    pub next_daily_reset_ms: i64,
}
