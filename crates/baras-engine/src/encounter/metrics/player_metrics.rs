use baras_types::PvpFaction;
use serde::{Deserialize, Serialize};

use crate::game_data::Discipline;

/// Per second = over the fight's `duration_ms`. History files have these names
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlayerMetrics {
    pub entity_id: i64,
    pub name: String,
    pub discipline: Option<Discipline>,
    pub discipline_name: Option<String>,
    pub class_name: Option<String>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
    /// Logged at this pull's start (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    /// Average 0-1, logged at this pull's start (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durability: Option<f32>,
    pub dps: i64,
    pub edps: i64,
    pub bossdps: i64,
    pub total_damage: i64,
    pub total_damage_effective: i64,
    pub total_damage_boss: i64,
    pub damage_crit_pct: f32,
    /// 0-100
    #[serde(default)]
    pub crit_damage_pct: f32,
    pub hps: i64,
    pub ehps: i64,
    pub total_healing: i64,
    pub total_healing_effective: i64,
    pub heal_crit_pct: f32,
    pub effective_heal_pct: f32,
    pub tps: i64,
    pub total_threat: i64,
    pub dtps: i64,
    pub edtps: i64,
    pub total_damage_taken: i64,
    pub total_damage_taken_effective: i64,
    pub abs: i64,
    pub total_shielding: i64,
    pub htps: i64,
    pub ehtps: i64,
    pub total_healing_received: i64,
    pub total_healing_received_effective: i64,
    pub defense_pct: f32,
    pub shield_pct: f32,
    pub total_shield_absorbed: i64,
    pub apm: f32,
    #[serde(default)]
    pub interrupt_casts: u32,

    /// Some only in PvP encounters
    #[serde(default)]
    pub pvp_faction: Option<PvpFaction>,
}
