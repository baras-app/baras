use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::PhaseType;
use super::summary::FinishedFight;
use crate::game_data::pvp_match_label;

#[derive(Debug, Clone, Default)]
pub struct EncounterHistory {
    summaries: Vec<FinishedFight>,
    pub(super) counts: PullCounts,
}

/// Of the instance being played, for the names
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct PullCounts {
    bosses: BTreeMap<String, u32>,
    trash: u32,
}

impl EncounterHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, summary: FinishedFight) {
        self.summaries.push(summary);
    }

    pub fn summaries(&self) -> &[FinishedFight] {
        &self.summaries
    }

    pub fn clear(&mut self) {
        self.summaries.clear();
        self.counts = PullCounts::default();
    }

    pub(crate) fn pull_counts(&self) -> &PullCounts {
        &self.counts
    }

    pub(crate) fn restored(summaries: Vec<FinishedFight>, counts: PullCounts) -> Self {
        Self { summaries, counts }
    }

    /// What the next fight of its kind is called: "Brontes - 3", "Raid Trash 4", "Tatooine - 3"
    pub(crate) fn next_name(
        &self,
        encounter_type: PhaseType,
        boss_name: Option<&str>,
        area_id: i64,
        area_name: &str,
    ) -> String {
        let before = match boss_name {
            Some(name) => self.counts.bosses.get(name).copied().unwrap_or(0),
            None => self.counts.trash,
        };
        let count = before + 1;
        match (encounter_type, boss_name) {
            (_, Some(name)) => format!("{name} - {count}"),
            (PhaseType::Raid, None) => format!("Raid Trash {count}"),
            (PhaseType::Flashpoint, None) => format!("Flashpoint Trash {count}"),
            (PhaseType::DummyParse, None) => format!("Dummy Parse {count}"),
            (PhaseType::PvP, None) => format!("{} - {count}", pvp_match_label(area_id)),
            (PhaseType::OpenWorld, None) if area_name.is_empty() => format!("Open World - {count}"),
            (PhaseType::OpenWorld, None) => format!("{area_name} - {count}"),
        }
    }

    pub(super) fn count(&mut self, boss_name: Option<&str>) {
        match boss_name {
            Some(name) => *self.counts.bosses.entry(name.to_string()).or_insert(0) += 1,
            None => self.counts.trash += 1,
        }
    }
}
