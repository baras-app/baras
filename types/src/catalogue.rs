//! Catalogue tab: one discipline's talent tree and effect menu, as the backend sends it

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogueRefresh {
    pub version: String,
    pub updated: bool,
}

/// Where a talent's taken/not-taken state comes from
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickSource {
    /// The user picked it
    Manual,
    /// The discipline's logs show it
    Log,
    /// Nothing known: the game's default pick
    #[default]
    Default,
    /// Not a choice
    Granted,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TalentEvidence {
    pub seen: String,
    pub character: String,
    pub count: u32,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TalentView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub ability_id: Option<i64>,
    /// The game's tooltip, value tokens as `#`
    #[serde(default)]
    pub description: Option<String>,
    pub level: u8,
    /// 1-3 picks or granted abilities, 4 passives, 0 always-on (not in the grid)
    pub column: u8,
    /// choice | ability | passive | core
    pub kind: String,
    pub taken: bool,
    pub origin: PickSource,
    pub is_default: bool,
    /// The logs can prove this pick
    pub detectable: bool,
    /// Last log sighting, on the row's detected talent only
    pub evidence: Option<TalentEvidence>,
    /// What taking it changes, e.g. "Frenzy Cooldown: -30 s"
    pub changes: Vec<String>,
}

/// A non-catalogue effect that tracks the same game effect
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverlapView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// built_in | edited | yours
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CatalogueEffectView {
    pub id: String,
    pub name: String,
    /// buff | proc | defensive | hot | dot | debuff | self_debuff | cooldown | tactical | implant | relic
    pub category: String,
    /// The game's tooltip for the ability or item, value tokens as `#`
    #[serde(default)]
    pub description: Option<String>,
    /// Tactical, implant or relic granting it
    #[serde(default)]
    pub item: Option<String>,
    /// game_data | curated | log
    pub source: String,
    pub enabled: bool,
    pub icon_id: Option<i64>,
    /// For this discipline, talents and the user's own values applied
    pub duration_secs: Option<f32>,
    pub base_duration_secs: Option<f32>,
    pub max_stacks: Option<i64>,
    pub display_targets: Vec<String>,
    /// Name of the talent that grants the ability
    pub requires_talent: Option<String>,
    pub talent_taken: bool,
    /// Talents changing it, e.g. "Short Fuse: duration -30 s"
    pub talent_changes: Vec<String>,
    pub user_modified: bool,
    /// What logs showed for this discipline, e.g. "30 s · 6 stacks · seen 104×"
    #[serde(default)]
    pub log_note: Option<String>,
    /// Logs saw it last longer or stack higher than the data says
    #[serde(default)]
    pub log_disagrees: bool,
    pub overlaps: Vec<OverlapView>,
    /// What using this entry instead of `overlaps` would change
    #[serde(default)]
    pub overlap_notes: Vec<String>,
}

/// Effects of yours that catalogue entries can take over, or have
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CatalogueView {
    /// Discipline enum name, e.g. "InnovativeOrdnance"
    pub discipline: String,
    pub display: String,
    pub class_name: String,
    pub mirror: Option<String>,
    pub talents: Vec<TalentView>,
    pub effects: Vec<CatalogueEffectView>,
    pub scanned_at: Option<String>,
    pub scanned_files: u32,
    /// A download source is set: the catalogue can be refreshed
    #[serde(default)]
    pub downloads: bool,
    /// For every discipline: effects the catalogue can take over
    #[serde(default)]
    pub movable: Vec<EffectMoveView>,
    /// Moves that can be undone
    #[serde(default)]
    pub moved: Vec<EffectMoveView>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TalentScanSummary {
    pub files: u32,
    pub events: u64,
    pub rows: u32,
}

/// Which effect stays on when a catalogue entry and an existing effect track the same thing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlapChoice {
    Catalogue,
    Mine,
    Both,
}
