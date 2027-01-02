pub use baras_types::{ChallengePlayerSummary, ChallengeSummary, PlayerMetrics};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Data Types (mirrors backend)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishedFight {
    pub fight_id: u64,
    pub name: String,
    pub kind: String,
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    pub duration_seconds: i64,
    pub success: bool,
    /// "win"/"loss"/"unknown"; None for non-arena encounters
    #[serde(default)]
    pub pvp_outcome: Option<String>,
    pub area_name: String,
    pub difficulty: Option<String>,
    pub boss_name: Option<String>,
    pub players: Vec<PlayerMetrics>,
    #[serde(default)]
    pub starts_section: bool,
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
    #[serde(default)]
    pub progress: Option<baras_types::history::FightProgress>,
}

impl FinishedFight {
    /// Boss pulls and dummy parses: trash and PvP fights have no others like them
    pub fn can_compare(&self) -> bool {
        self.boss_name.is_some() && self.pvp_outcome.is_none()
    }

    pub fn can_share(&self) -> bool {
        self.boss_name.is_some() && !self.partial
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

/// From entering the instance to the end of its last encounter; None in the open world
pub fn time_in_instance(section: &[FinishedFight]) -> Option<i64> {
    use baras_types::history::iso_to_ms;
    let entered = iso_to_ms(section.first()?.instance_entered.as_deref()?)?;
    let end = section
        .iter()
        .filter_map(|e| e.end.as_deref().and_then(iso_to_ms))
        .max()?;
    (end > entered).then_some((end - entered) / 1000)
}

/// First and last log line of the whole area visit holding this fight, and the line it was entered on
pub fn area_lines(encounters: &[FinishedFight], fight_id: u64) -> Option<(u64, u64, Option<u64>)> {
    let (_, _, fights) = group_by_area(encounters)
        .into_iter()
        .find(|(_, _, fights)| fights.iter().any(|f| f.fight_id == fight_id))?;
    let start = fights.iter().filter_map(|f| f.event_start_line).min()?;
    let end = fights.iter().filter_map(|f| f.event_end_line).max()?;
    Some((start, end, fights.first()?.area_entered_line))
}

pub fn group_by_area(encounters: &[FinishedFight]) -> Vec<(String, Option<String>, Vec<&FinishedFight>)> {
    let mut sections: Vec<(String, Option<String>, Vec<&FinishedFight>)> = Vec::new();

    for enc in encounters.iter() {
        let area_changed = sections
            .last()
            .is_some_and(|s| s.0 != enc.area_name || s.1 != enc.difficulty);

        if enc.starts_section || sections.is_empty() || area_changed {
            sections.push((enc.area_name.clone(), enc.difficulty.clone(), vec![enc]));
        } else if let Some(section) = sections.last_mut() {
            section.2.push(enc);
        }
    }

    sections
}
