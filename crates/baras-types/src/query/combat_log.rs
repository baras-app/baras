use serde::{Deserialize, Serialize};

use super::EventKind;
use crate::MitigationType;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcHealthRow {
    pub name: String,
    pub first_seen_secs: f32,
    pub death_time_secs: Option<f32>,
    pub max_hp: i64,
    pub final_hp: i64,
    pub final_hp_pct: f32,
    /// As classified at parse time
    #[serde(default)]
    pub is_boss: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatLogRow {
    pub row_idx: u64,
    pub time_secs: f32,
    pub timestamp_ms: i64,
    pub source_name: String,
    pub source_type: String,
    pub target_name: String,
    pub target_type: String,
    pub kind: EventKind,
    /// As the log names the kind of line, in the game's language
    pub effect_type: String,
    pub ability_name: String,
    pub ability_id: i64,
    pub effect_name: String,
    /// Effective damage or heal, stack count or resource amount
    pub value: i32,
    pub absorbed: i32,
    /// heal_amount - heal_effective
    pub overheal: i32,
    pub threat: f32,
    pub is_crit: bool,
    pub damage_type: String,
    /// None for a plain hit
    pub mitigation: Option<MitigationType>,
    pub effect_id: i64,
    /// Consistent across encounters
    pub source_class_id: i64,
    /// Consistent across encounters
    pub target_class_id: i64,
    /// Per-spawn instance ids (what `id:` filters match on)
    #[serde(default)]
    pub source_id: i64,
    #[serde(default)]
    pub target_id: i64,
    /// 0 when the entity has no HP data
    #[serde(default)]
    pub source_hp: i32,
    #[serde(default)]
    pub source_max_hp: i32,
    #[serde(default)]
    pub target_hp: i32,
    #[serde(default)]
    pub target_max_hp: i32,
    /// None for empty entities
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_z: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_facing: Option<f32>,
    /// None for empty entities
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_z: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_facing: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogEventCategory {
    Damage,
    Healing,
    /// AbilityActivate/Deactivate/Interrupt/Cancel
    Actions,
    Effects,
    /// TargetSet/TargetCleared
    Targeting,
    /// ModifyThreat/Taunt
    Threat,
    Charges,
    /// Spend/Restore
    Resources,
    /// EnterCombat/ExitCombat/Death/Revived
    Combat,
    Other,
}

impl LogEventCategory {
    pub const ALL: [Self; 10] = [
        Self::Damage,
        Self::Healing,
        Self::Actions,
        Self::Effects,
        Self::Targeting,
        Self::Threat,
        Self::Charges,
        Self::Resources,
        Self::Combat,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::Healing => "Healing",
            Self::Actions => "Actions",
            Self::Effects => "Effects",
            Self::Targeting => "Targeting",
            Self::Threat => "Threat",
            Self::Charges => "Charges",
            Self::Resources => "Resources",
            Self::Combat => "Combat State",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CombatLogFilters {
    pub categories: Vec<LogEventCategory>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcSpawn {
    pub name: String,
    pub id: i64,
    pub first_hit_secs: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GroupedEntityNames {
    pub friendly: Vec<String>,
    pub npcs: Vec<String>,
    /// NPC names seen more than once, ordered by first hit
    #[serde(default)]
    pub npc_spawns: Vec<NpcSpawn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatLogFindMatch {
    pub pos: u64,
    pub row_idx: u64,
}
