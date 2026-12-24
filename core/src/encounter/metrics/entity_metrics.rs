use baras_types::PvpFaction;

use crate::combat_log::EntityType;
use crate::encounter::PlayerGear;
use crate::game_data::Discipline;

use super::PlayerMetrics;

/// What a player, companion or NPC did in a fight. Per second = over the fight's `duration_ms`
#[derive(Debug, Clone)]
pub struct EntityMetrics {
    pub entity_id: i64,
    pub name: &'static str,
    pub entity_type: EntityType,
    /// Some only in PvP, for players
    pub pvp_faction: Option<PvpFaction>,
    pub discipline: Option<Discipline>,
    pub discipline_name: Option<String>,
    pub class_name: Option<String>,
    /// Logged at this pull's start
    pub gear: PlayerGear,
    pub total_damage: i64,
    pub total_damage_boss: i64,
    pub total_damage_effective: i64,
    pub dps: i32,
    pub edps: i32,
    pub bossdps: i32,
    pub damage_crit_pct: f32,
    /// 0-100
    pub crit_damage_pct: f32,
    pub total_healing: i64,
    pub total_healing_effective: i64,
    pub hps: i32,
    pub ehps: i32,
    pub heal_crit_pct: f32,
    pub effective_heal_pct: f32,
    pub abs: i32,
    pub total_shielding: i64,
    pub total_damage_taken: i64,
    pub total_damage_taken_effective: i64,
    pub dtps: i32,
    pub edtps: i32,
    pub htps: i32,
    pub ehtps: i32,
    pub total_healing_received: i64,
    pub total_healing_received_effective: i64,
    pub defense_pct: f32,
    pub shield_pct: f32,
    pub total_shield_absorbed: i64,
    pub taunt_count: u32,
    pub apm: f32,
    pub tps: i32,
    pub total_threat: i64,
    pub interrupt_casts: u32,

    // ─── Counts behind the percentages ──────────────────────────────────────
    pub actions: u32,
    pub hits: u32,
    pub crit_hits: u32,
    pub heals: u32,
    pub crit_heals: u32,
    pub total_damage_absorbed: i64,
    /// Hits and those defended
    pub attacks_received: u32,
    pub hits_received: u32,
    /// Dodged, parried, resisted, deflected or missed
    pub attacks_defended: u32,
    pub hits_shielded: u32,
}

impl EntityMetrics {
    pub fn to_player_metrics(&self) -> PlayerMetrics {
        PlayerMetrics {
            entity_id: self.entity_id,
            name: self.name.to_string(),
            discipline: self.discipline,
            discipline_name: self.discipline_name.clone(),
            class_name: self.class_name.clone(),
            class_icon: self.discipline.map(|d| d.icon_name().to_string()),
            role_icon: self.discipline.map(|d| d.role().icon_name().to_string()),
            item_rating: self.gear.item_rating,
            durability: self.gear.durability,
            dps: self.dps as i64,
            edps: self.edps as i64,
            bossdps: self.bossdps as i64,
            total_damage: self.total_damage,
            total_damage_effective: self.total_damage_effective,
            total_damage_boss: self.total_damage_boss,
            damage_crit_pct: self.damage_crit_pct,
            crit_damage_pct: self.crit_damage_pct,
            hps: self.hps as i64,
            ehps: self.ehps as i64,
            total_healing: self.total_healing,
            total_healing_effective: self.total_healing_effective,
            heal_crit_pct: self.heal_crit_pct,
            effective_heal_pct: self.effective_heal_pct,
            tps: self.tps as i64,
            total_threat: self.total_threat,
            dtps: self.dtps as i64,
            edtps: self.edtps as i64,
            total_damage_taken: self.total_damage_taken,
            total_damage_taken_effective: self.total_damage_taken_effective,
            abs: self.abs as i64,
            total_shielding: self.total_shielding,
            htps: self.htps as i64,
            ehtps: self.ehtps as i64,
            total_healing_received: self.total_healing_received,
            total_healing_received_effective: self.total_healing_received_effective,
            defense_pct: self.defense_pct,
            shield_pct: self.shield_pct,
            total_shield_absorbed: self.total_shield_absorbed,
            apm: self.apm,
            interrupt_casts: self.interrupt_casts,
            pvp_faction: self.pvp_faction,
        }
    }
}
