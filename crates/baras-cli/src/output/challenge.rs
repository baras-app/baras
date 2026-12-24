use serde::{Deserialize, Serialize};

use baras_engine::encounter::summary::{ChallengePlayerSummary, ChallengeSummary};
use baras_types::ChallengeMetric;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeReport {
    pub name: String,
    pub metric: ChallengeMetric,
    pub value: i64,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    /// Highest first
    pub players: Vec<ChallengePlayer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengePlayer {
    pub id: i64,
    pub name: String,
    pub value: i64,
    /// Share of the challenge's value, 0-100
    pub percent: f32,
    pub per_second: Option<f32>,
}

impl From<&ChallengeSummary> for ChallengeReport {
    fn from(c: &ChallengeSummary) -> Self {
        Self {
            name: c.name.clone(),
            metric: c.metric,
            value: c.total_value,
            duration_secs: c.duration_secs,
            per_second: c.per_second,
            players: players(&c.by_player),
        }
    }
}

pub(super) fn players(by_player: &[ChallengePlayerSummary]) -> Vec<ChallengePlayer> {
    by_player
        .iter()
        .map(|p| ChallengePlayer {
            id: p.entity_id,
            name: p.name.clone(),
            value: p.value,
            percent: p.percent,
            per_second: p.per_second,
        })
        .collect()
}
