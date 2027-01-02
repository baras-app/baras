use serde::{Deserialize, Serialize};

use crate::{ChallengeColumns, ChallengeMetric};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeSummary {
    /// Of its definition
    pub id: String,
    pub name: String,
    pub metric: ChallengeMetric,
    pub total_value: i64,
    pub event_count: u32,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
    pub columns: ChallengeColumns,
    /// None = use overlay default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    /// Per-occurrence challenges only
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<ChallengeOccurrenceSummary>,
    pub personal_best: bool,
}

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
