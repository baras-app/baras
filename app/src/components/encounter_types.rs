use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Data Types (mirrors backend)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerMetrics {
    pub entity_id: i64,
    pub name: String,
    #[serde(default)]
    pub discipline_name: Option<String>,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub class_icon: Option<String>,
    #[serde(default)]
    pub role_icon: Option<String>,
    /// Logged at the pull's start (8.0+)
    #[serde(default)]
    pub item_rating: Option<u16>,
    /// 0-1, logged at the pull's start (8.0+)
    #[serde(default)]
    pub durability: Option<f32>,
    pub dps: i64,
    pub edps: i64,
    pub bossdps: i64,
    pub total_damage: i64,
    pub total_damage_effective: i64,
    pub total_damage_boss: i64,
    pub damage_crit_pct: f32,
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
    #[serde(default)]
    pub htps: i64,
    #[serde(default)]
    pub ehtps: i64,
    #[serde(default)]
    pub total_healing_received: i64,
    #[serde(default)]
    pub total_healing_received_effective: i64,
    pub apm: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncounterSummary {
    pub encounter_id: u64,
    pub display_name: String,
    pub encounter_type: String,
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
    pub duration_seconds: i64,
    pub success: bool,
    /// "win"/"loss"/"unknown"; None for non-arena encounters
    #[serde(default)]
    pub pvp_outcome: Option<String>,
    pub area_name: String,
    pub difficulty: Option<String>,
    pub boss_name: Option<String>,
    pub player_metrics: Vec<PlayerMetrics>,
    #[serde(default)]
    pub is_phase_start: bool,
    #[serde(default)]
    pub instance_entered: Option<String>,
    #[serde(default)]
    pub npc_names: Vec<String>,
    #[serde(default)]
    pub challenges: Vec<ChallengeSummary>,
    #[serde(default)]
    pub area_entered_line: Option<u64>,
    #[serde(default)]
    pub event_start_line: Option<u64>,
    #[serde(default)]
    pub event_end_line: Option<u64>,
    #[serde(default)]
    pub parsely_link: Option<String>,
    #[serde(default)]
    pub partial: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeSummary {
    pub name: String,
    pub metric: String,
    pub total_value: i64,
    pub event_count: u32,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
    #[serde(default)]
    pub columns: String,
    #[serde(default)]
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub occurrences: Vec<ChallengeOccurrenceSummary>,
}

/// Mirrors core's `ChallengeOccurrenceSummary`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeOccurrenceSummary {
    pub duration_secs: f32,
    pub total_value: i64,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengePlayerSummary {
    pub entity_id: i64,
    pub name: String,
    pub value: i64,
    pub percent: f32,
    pub per_second: Option<f32>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

/// From entering the instance to the end of its last encounter; None in the open world
pub fn time_in_instance(section: &[EncounterSummary]) -> Option<i64> {
    use baras_types::history::iso_to_ms;
    let entered = iso_to_ms(section.first()?.instance_entered.as_deref()?)?;
    let end = section
        .iter()
        .filter_map(|e| e.end_time.as_deref().and_then(iso_to_ms))
        .max()?;
    (end > entered).then(|| (end - entered) / 1000)
}

pub fn group_by_area(encounters: &[EncounterSummary]) -> Vec<(String, Option<String>, Vec<&EncounterSummary>)> {
    let mut sections: Vec<(String, Option<String>, Vec<&EncounterSummary>)> = Vec::new();

    for enc in encounters.iter() {
        let area_changed = sections
            .last()
            .is_some_and(|s| s.0 != enc.area_name || s.1 != enc.difficulty);

        if enc.is_phase_start || sections.is_empty() || area_changed {
            sections.push((enc.area_name.clone(), enc.difficulty.clone(), vec![enc]));
        } else if let Some(section) = sections.last_mut() {
            section.2.push(enc);
        }
    }

    sections
}
