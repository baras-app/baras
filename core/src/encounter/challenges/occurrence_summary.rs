use std::collections::HashMap;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::ChallengeOccurrence;
use crate::encounter::summary::ChallengePlayerSummary;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeOccurrenceSummary {
    pub duration_secs: f32,
    pub total_value: i64,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
}

impl ChallengeOccurrenceSummary {
    /// A window still open is cut off at `now`
    pub(in crate::encounter) fn new(
        o: &ChallengeOccurrence,
        now: Option<NaiveDateTime>,
        name_of: impl Fn(i64) -> String,
    ) -> Self {
        let duration_secs = o.duration_secs(now.unwrap_or(o.start)).max(1.0);
        Self {
            duration_secs,
            total_value: o.value,
            per_second: rate(o.value, duration_secs),
            by_player: player_summaries(&o.by_player, o.value, duration_secs, name_of),
        }
    }
}

pub(in crate::encounter) fn rate(value: i64, duration_secs: f32) -> Option<f32> {
    (value > 0).then(|| value as f32 / duration_secs)
}

/// Highest first
pub(in crate::encounter) fn player_summaries(
    by_player: &HashMap<i64, i64>,
    total: i64,
    duration_secs: f32,
    name_of: impl Fn(i64) -> String,
) -> Vec<ChallengePlayerSummary> {
    let mut lines: Vec<ChallengePlayerSummary> = by_player
        .iter()
        .map(|(&entity_id, &value)| ChallengePlayerSummary {
            entity_id,
            name: name_of(entity_id),
            value,
            percent: if total > 0 {
                value as f32 / total as f32 * 100.0
            } else {
                0.0
            },
            per_second: rate(value, duration_secs),
        })
        .collect();
    lines.sort_by_key(|x| (std::cmp::Reverse(x.value), x.entity_id));
    lines
}
