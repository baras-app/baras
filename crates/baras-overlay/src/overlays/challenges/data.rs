use std::collections::HashMap;

use baras_core::context::ChallengeColumns;
use tiny_skia::Color;

use crate::class_icons::Role;

#[derive(Debug, Clone, Default)]
pub struct ChallengeData {
    pub entries: Vec<ChallengeEntry>,
    pub boss_name: Option<String>,
    pub duration_secs: f32,
    /// phase_id → seconds
    pub phase_durations: HashMap<String, f32>,
}

#[derive(Debug, Clone)]
pub struct ChallengeEntry {
    pub name: String,
    pub value: i64,
    pub event_count: u32,
    pub per_second: Option<f32>,
    /// Sorted by value, descending
    pub by_player: Vec<PlayerContribution>,
    /// Differs from the encounter's for phase-specific challenges
    pub duration_secs: f32,
    pub enabled: bool,
    pub color: Option<Color>,
    pub columns: ChallengeColumns,
    /// One window of a per-occurrence challenge; drawn in a lighter shade
    pub is_occurrence: bool,
}

impl Default for ChallengeEntry {
    fn default() -> Self {
        Self {
            name: String::new(),
            value: 0,
            event_count: 0,
            per_second: None,
            by_player: Vec::new(),
            duration_secs: 0.0,
            enabled: true,
            color: None,
            columns: ChallengeColumns::default(),
            is_occurrence: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerContribution {
    pub entity_id: i64,
    pub name: String,
    pub value: i64,
    /// 0.0-100.0
    pub percent: f32,
    pub per_second: Option<f32>,
    pub is_local: bool,
    pub class_icon: Option<String>,
    pub discipline_icon: Option<String>,
    pub role: Option<Role>,
    pub class_name: Option<String>,
}
