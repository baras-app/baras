//! What the service sends to the personal overlay

/// Data for the personal overlay
#[derive(Debug, Clone, Default)]
pub struct PersonalStats {
    pub encounter_name: Option<String>,
    pub difficulty: Option<String>,
    pub encounter_time_secs: u64,
    pub encounter_count: usize,
    pub class_discipline: Option<String>,
    pub apm: f32,
    pub dps: i32,
    pub bossdps: i32,
    pub edps: i32,
    pub total_damage: i64,
    pub total_damage_boss: i64,
    pub hps: i32,
    pub ehps: i32,
    pub total_healing: i64,
    pub total_healing_effective: i64,
    pub dtps: i32,
    pub edtps: i32,
    pub total_damage_taken: i64,
    pub total_damage_taken_effective: i64,
    /// Effective healing received per second / total
    pub ehtps: i32,
    pub total_healing_received_effective: i64,
    pub tps: i32,
    pub total_threat: i64,
    pub damage_crit_pct: f32,
    pub heal_crit_pct: f32,
    pub effective_heal_pct: f32,
    pub defense_pct: f32,
    pub shield_pct: f32,
    pub total_shield_absorbed: i64,
    pub current_phase: Option<String>,
    pub phase_time_secs: f32,
}
