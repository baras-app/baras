use baras_types::PvpFaction;
use serde::{Deserialize, Serialize};

use crate::game_data::Discipline;

/// Unified player metrics struct for use across crate boundaries.
/// This is the canonical representation used by service and overlay layers.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlayerMetrics {
    pub entity_id: i64,
    pub name: String,
    pub discipline: Option<Discipline>,
    pub discipline_name: Option<String>,
    pub class_name: Option<String>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
    /// Item rating logged at this pull's start (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    /// Average durability (0-1) logged at this pull's start (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durability: Option<f32>,

    // Damage dealing
    pub dps: i64,
    pub edps: i64,
    pub bossdps: i64,
    pub total_damage: i64,
    pub total_damage_effective: i64,
    pub total_damage_boss: i64,
    pub damage_crit_pct: f32,
    /// Share of damage dealt by crits, 0-100
    #[serde(default)]
    pub crit_damage_pct: f32,

    // Healing
    pub hps: i64,
    pub ehps: i64,
    pub total_healing: i64,
    pub total_healing_effective: i64,
    pub heal_crit_pct: f32,
    pub effective_heal_pct: f32,

    // Threat
    pub tps: i64,
    pub total_threat: i64,

    // Damage taken
    pub dtps: i64,
    pub edtps: i64,
    pub total_damage_taken: i64,
    pub total_damage_taken_effective: i64,

    // Shielding (absorbs)
    pub abs: i64,
    pub total_shielding: i64,

    // Healing received
    pub htps: i64,
    pub ehtps: i64,
    pub total_healing_received: i64,
    pub total_healing_received_effective: i64,

    // Tank stats
    pub defense_pct: f32,
    pub shield_pct: f32,
    pub total_shield_absorbed: i64,

    // Activity
    pub apm: f32,
    #[serde(default)]
    pub interrupt_casts: u32,

    /// Faction relative to the local player (Some only in PvP encounters)
    #[serde(default)]
    pub pvp_faction: Option<PvpFaction>,
}
