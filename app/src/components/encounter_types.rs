pub use baras_types::{ChallengePlayerSummary, ChallengeSummary, PlayerMetrics};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Data Types (mirrors backend)
// ─────────────────────────────────────────────────────────────────────────────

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
