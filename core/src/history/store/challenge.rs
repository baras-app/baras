//! A pull's challenge lines with their per-occurrence windows, and the log
//! owner's view of one

use serde::{Deserialize, Serialize};

use baras_types::history::{BestOccurrence, PullChallenge, challenge_is_neutral};

use crate::encounter::challenges::occurrence_summary::ChallengeOccurrenceSummary;
use crate::encounter::summary::ChallengeSummary;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeLine {
    pub name: String,
    pub metric: String,
    pub total_value: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_second: Option<f32>,
    /// `(entity_id, value)` sorted by value desc
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_player: Vec<(i64, i64)>,
    /// 0 in files written before v13
    #[serde(default)]
    pub duration_secs: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<OccurrenceLine>,
    /// Off for call-out challenges, kept out of the personal bests
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub personal_best: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OccurrenceLine {
    pub duration_secs: f32,
    pub total_value: i64,
    /// `(entity_id, value)` sorted by value desc
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_player: Vec<(i64, i64)>,
}

impl From<&ChallengeOccurrenceSummary> for OccurrenceLine {
    fn from(o: &ChallengeOccurrenceSummary) -> Self {
        Self {
            duration_secs: o.duration_secs,
            total_value: o.total_value,
            by_player: o.by_player.iter().map(|p| (p.entity_id, p.value)).collect(),
        }
    }
}

fn value_of(by_player: &[(i64, i64)], owner: i64) -> Option<i64> {
    by_player.iter().find(|(id, _)| *id == owner).map(|(_, v)| *v)
}

fn rate(value: i64, duration_secs: f32) -> Option<f32> {
    (duration_secs > 0.0).then(|| value as f32 / duration_secs)
}

/// Counts (`metric` is the summary's `{:?}` of `ChallengeMetric`) are
/// compared raw; amounts per second
fn is_count(metric: &str) -> bool {
    matches!(
        metric,
        "AbilityCount" | "EffectCount" | "EffectStacks" | "InterruptCount"
    )
}

impl ChallengeLine {
    /// The owner's value, or `None` when they have no entry or the challenge
    /// is kept out of the bests
    pub(crate) fn for_owner(&self, owner: i64) -> Option<PullChallenge> {
        if !self.personal_best {
            return None;
        }
        let value = value_of(&self.by_player, owner)?;
        let counts = is_count(&self.metric);
        let owner_rate = |v: i64, d: f32| if counts { None } else { rate(v, d) };
        // Files before v13 have no duration; it is recoverable from the rate
        let duration = if self.duration_secs > 0.0 {
            self.duration_secs
        } else {
            self.per_second
                .filter(|ps| *ps > 0.0)
                .map_or(0.0, |ps| self.total_value as f32 / ps)
        };
        // Highest per-second when windows have durations, else highest value;
        // the earlier window wins a tie
        let best_single = self
            .occurrences
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                let v = value_of(&o.by_player, owner)?;
                Some(BestOccurrence {
                    number: i as u16 + 1,
                    value: v,
                    per_second: owner_rate(v, o.duration_secs),
                })
            })
            .reduce(|best, b| {
                let key = |x: &BestOccurrence| (x.per_second.unwrap_or(0.0), x.value);
                if key(&b) > key(&best) { b } else { best }
            });
        Some(PullChallenge {
            name: self.name.clone(),
            value,
            per_second: owner_rate(value, duration),
            best_single,
            neutral: challenge_is_neutral(&self.metric),
        })
    }
}

impl From<&ChallengeSummary> for ChallengeLine {
    fn from(c: &ChallengeSummary) -> Self {
        Self {
            name: c.name.clone(),
            metric: c.metric.clone(),
            total_value: c.total_value,
            per_second: c.per_second,
            by_player: c.by_player.iter().map(|p| (p.entity_id, p.value)).collect(),
            duration_secs: c.duration_secs,
            occurrences: c.occurrences.iter().map(OccurrenceLine::from).collect(),
            personal_best: c.personal_best,
        }
    }
}
