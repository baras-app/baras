//! Catalogue tab: one discipline's talent tree and effect menu, as the backend sends it

use serde::{Deserialize, Serialize};

use crate::DisplayTarget;

/// Effect categories in menu order, with their label
pub const CATEGORIES: [(&str, &str); 11] = [
    ("buff", "Buffs"),
    ("proc", "Procs"),
    ("defensive", "Defensives"),
    ("hot", "HoTs"),
    ("dot", "DoTs"),
    ("debuff", "Debuffs"),
    ("self_debuff", "On you"),
    ("cooldown", "Cooldowns"),
    ("tactical", "Tacticals"),
    ("implant", "Implants"),
    ("relic", "Relics"),
];

/// Where a talent's taken/not-taken state comes from
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickSource {
    /// The user picked it
    Manual,
    /// The discipline's logs show it
    Log,
    /// Nothing known: the game's default pick
    Default,
    /// Not a choice: every character of the discipline has it
    Granted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalentKind {
    /// One of three picks in a row
    Choice,
    /// Granted active ability
    Ability,
    /// Granted passive (fourth column)
    Passive,
    /// Always-on support talent, not drawn in the grid
    Core,
}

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub ability_id: Option<i64>,
    /// The game's tooltip, value tokens as `#`
    pub description: Option<String>,
    pub level: u8,
    /// 1-3 picks or granted abilities, 4 passives, 0 always-on (not in the grid)
    pub column: u8,
    pub kind: TalentKind,
    pub taken: bool,
    pub origin: PickSource,
    /// The logs can prove this pick
    pub detectable: bool,
    /// Last log sighting, on the row's detected talent only
    pub evidence: Option<RowEvidence>,
    /// What taking it changes, e.g. "Frenzy Cooldown: -30 s"
    pub changes: Vec<String>,
}

/// A non-catalogue effect that tracks the same game effect
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlapView {
    pub name: String,
    pub enabled: bool,
    /// built-in | edited built-in | yours
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogueEffectView {
    pub id: String,
    pub name: String,
    /// A key of `CATEGORIES`
    pub category: String,
    /// The game's tooltip for the ability or item, value tokens as `#`
    pub description: Option<String>,
    /// Tactical, implant or relic granting it
    pub item: Option<String>,
    /// game_data | curated | log
    pub source: String,
    pub enabled: bool,
    pub icon_id: i64,
    /// For this discipline, talents and the user's own values applied
    pub duration_secs: Option<f32>,
    pub base_duration_secs: Option<f32>,
    pub max_stacks: Option<i64>,
    pub display_targets: Vec<DisplayTarget>,
    /// Name of the talent that grants the ability
    pub requires_talent: Option<String>,
    pub talent_taken: bool,
    /// Talents changing it, e.g. "Short Fuse: duration -30 s"
    pub talent_changes: Vec<String>,
    pub user_modified: bool,
    /// What logs showed for this discipline, e.g. "30 s · 6 stacks · seen 104×"
    pub log_note: Option<String>,
    /// Logs saw it last longer or stack higher than the data says
    pub log_disagrees: bool,
    pub overlaps: Vec<OverlapView>,
    /// What using this entry instead of `overlaps` would change
    pub overlap_notes: Vec<String>,
}

/// Effects of yours that catalogue entries can take over, or have
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectMoveView {
    /// Id of its first effect: names the move in commands
    pub id: String,
    /// Names of the old effects
    pub names: Vec<String>,
    /// Names of the entries
    pub entries: Vec<String>,
    /// What would not carry over; empty = safe
    pub notes: Vec<String>,
    /// The user chose to keep the old effects
    pub kept: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogueView {
    /// Discipline enum name, e.g. "InnovativeOrdnance"
    pub discipline: String,
    pub mirror: Option<String>,
    pub talents: Vec<TalentView>,
    pub effects: Vec<CatalogueEffectView>,
    pub scanned_at: Option<String>,
    pub scanned_files: u32,
    /// For every discipline: effects the catalogue can take over
    pub movable: Vec<EffectMoveView>,
    /// Moves that can be undone
    pub moved: Vec<EffectMoveView>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LogScan {
    pub files: u32,
    /// Rows whose detected talent changed
    pub rows: u32,
    /// Rows written at all (newer sighting of the same talent included)
    pub updated: u32,
}

/// Which effect stays on when a catalogue entry and an existing effect track the same thing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlapChoice {
    Catalogue,
    Mine,
    Both,
}
