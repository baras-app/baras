use serde::{Deserialize, Serialize};

use crate::encounter::summary::{ChallengePlayerSummary, ChallengeSummary};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeReport {
    pub name: String,
    /// e.g. `damage_taken`
    pub metric: String,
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
            metric: snake_case(&c.metric),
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

/// The summary holds the metric's Rust name
fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
