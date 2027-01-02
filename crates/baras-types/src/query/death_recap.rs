use crate::PvpFaction;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerDeath {
    pub name: String,
    pub death_time_secs: f32,
    /// None = stayed dead
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revive_time_secs: Option<f32>,
    /// PvP only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<PvpFaction>,
    /// PvP only
    #[serde(default)]
    pub is_local: bool,
    /// PvP only
    #[serde(default)]
    pub local_kill: bool,
    /// Filled where asked for (Compare)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub killed_by: Option<String>,
    /// Filled where asked for (finished PvE pulls in the Overview)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<StuckVerdict>,
}

/// A death nothing explains (no hit, fall, NPC or drop) read as a /stuck
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StuckVerdict {
    /// In the pull's last seconds
    Likely,
    /// On a fight whose boss marks every unexplained death a /stuck
    ByElimination,
}

impl StuckVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Likely => "Unknown (likely /stuck)",
            Self::ByElimination => "/stuck",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapKillingBlow {
    pub ability_name: String,
    pub source_name: String,
    pub amount: i32,
    pub overkill: i32,
    pub is_crit: bool,
    pub damage_type: String,
    /// The NPC the death line names is given as `ability_name`
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub no_damage: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapDamageRow {
    pub ability_name: String,
    #[serde(default)]
    pub ability_id: i64,
    pub hits: u32,
    pub crits: u32,
    pub total: i64,
    pub max_hit: i32,
    pub absorbed: i64,
    /// "kinetic" | "energy" | "internal" | "elemental"; empty when the log gave none
    #[serde(default)]
    pub damage_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapDamageSource {
    pub source_name: String,
    pub source_id: i64,
    pub hits: u32,
    pub crits: u32,
    pub total: i64,
    pub max_hit: i32,
    pub absorbed: i64,
    pub abilities: Vec<DeathRecapDamageRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapHealRow {
    pub ability_name: String,
    #[serde(default)]
    pub ability_id: i64,
    pub casts: u32,
    pub effective: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapHealSource {
    pub source_name: String,
    pub source_id: i64,
    pub casts: u32,
    pub effective: i64,
    pub abilities: Vec<DeathRecapHealRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathRecapEventKind {
    Damage,
    Heal,
    Death,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapEvent {
    pub time_secs: f32,
    pub kind: DeathRecapEventKind,
    pub source_name: String,
    pub ability_name: String,
    /// 0 for the death row
    #[serde(default)]
    pub ability_id: i64,
    pub value: i32,
    pub absorbed: i32,
    pub is_crit: bool,
    /// Dodge/parry/miss/...
    pub avoided: bool,
    /// Empty for heals, the death, and untyped hits
    #[serde(default)]
    pub damage_type: String,
    /// Last known sample
    pub hp_pct: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapHpPoint {
    pub time_secs: f32,
    pub hp_pct: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapEffect {
    pub effect_id: i64,
    pub effect_name: String,
    /// 0 when no apply was logged (up since before combat)
    pub ability_id: i64,
    pub source_name: String,
    /// Not a player or companion
    pub from_npc: bool,
    /// 1 for effects that do not stack
    pub stacks: i32,
    /// A start before the recap window is kept as logged; an end never passes the death
    pub windows: Vec<(f32, f32)>,
    /// From the last change before the recap window on
    #[serde(default)]
    pub stack_changes: Vec<(f32, i32)>,
    pub active_at_death: bool,
    #[serde(default)]
    pub is_defensive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecapDefensive {
    pub ability_id: i64,
    pub ability_name: String,
    pub last_used_secs: f32,
    pub uses: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeathRecap {
    pub player_name: String,
    pub death_time_secs: f32,
    /// 15s before death; events up to 3s after it are included since killing damage often logs after the death
    pub window_start_secs: f32,
    pub phase_name: Option<String>,
    pub killing_blow: Option<DeathRecapKillingBlow>,
    pub damage_total: i64,
    pub absorbed_total: i64,
    pub healing_total: i64,
    pub hp_timeline: Vec<DeathRecapHpPoint>,
    pub damage_rows: Vec<DeathRecapDamageSource>,
    pub healing_rows: Vec<DeathRecapHealSource>,
    pub events: Vec<DeathRecapEvent>,
    /// Enemy-applied first, then those up at the death, then by start
    #[serde(default)]
    pub effects: Vec<DeathRecapEffect>,
    /// Latest press first
    #[serde(default)]
    pub defensives: Vec<DeathRecapDefensive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<StuckVerdict>,
}
