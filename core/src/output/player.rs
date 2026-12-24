use baras_types::PvpFaction;
use serde::{Deserialize, Serialize};

use crate::encounter::metrics::PlayerMetrics;
use crate::game_data::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    Friendly,
    Enemy,
}

/// Whole-fight totals. Per second = total * 1000 / the fight's `duration_ms`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerReport {
    pub id: i64,
    pub name: String,
    /// English, whatever language the log is in
    pub discipline: Option<String>,
    pub class: Option<String>,
    /// `tank`, `healer` or `dps`
    pub role: Option<String>,
    pub item_rating: Option<u16>,
    /// PvP only, seen from the player who logged
    pub team: Option<Team>,
    pub damage: i64,
    pub damage_effective: i64,
    pub damage_boss: i64,
    /// Healing and healing_effective include shielding
    pub healing: i64,
    pub healing_effective: i64,
    pub shielding: i64,
    pub healing_received: i64,
    pub healing_received_effective: i64,
    pub damage_taken: i64,
    pub damage_taken_effective: i64,
    pub threat: i64,
    pub interrupts: u32,
    pub actions_per_minute: f32,
    /// Percentages are 0-100
    pub damage_crit_pct: f32,
    pub healing_crit_pct: f32,
}

impl From<PvpFaction> for Team {
    fn from(faction: PvpFaction) -> Self {
        match faction {
            PvpFaction::Friendly => Self::Friendly,
            PvpFaction::Enemy => Self::Enemy,
        }
    }
}

pub(super) fn role_name(role: Role) -> String {
    match role {
        Role::Tank => "tank",
        Role::Healer => "healer",
        Role::Dps => "dps",
    }
    .to_string()
}

impl From<&PlayerMetrics> for PlayerReport {
    fn from(m: &PlayerMetrics) -> Self {
        Self {
            id: m.entity_id,
            name: m.name.clone(),
            discipline: m.discipline.map(|d| d.name().to_string()),
            class: m.discipline.map(|d| d.class().name().to_string()),
            role: m.discipline.map(|d| role_name(d.role())),
            item_rating: m.item_rating,
            team: m.pvp_faction.map(Team::from),
            damage: m.total_damage,
            damage_effective: m.total_damage_effective,
            damage_boss: m.total_damage_boss,
            healing: m.total_healing,
            healing_effective: m.total_healing_effective,
            shielding: m.total_shielding,
            healing_received: m.total_healing_received,
            healing_received_effective: m.total_healing_received_effective,
            damage_taken: m.total_damage_taken,
            damage_taken_effective: m.total_damage_taken_effective,
            threat: m.total_threat,
            interrupts: m.interrupt_casts,
            actions_per_minute: m.apm,
            damage_crit_pct: m.damage_crit_pct,
            healing_crit_pct: m.heal_crit_pct,
        }
    }
}
