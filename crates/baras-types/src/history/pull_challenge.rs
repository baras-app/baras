use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PullChallenge {
    pub name: String,
    pub value: i64,
    pub per_second: Option<f32>,
    #[serde(default)]
    pub best_single: Option<BestOccurrence>,
    /// See `challenge_is_neutral`
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub neutral: bool,
}

/// Hits taken, a debuff's applications or stacks: Compare colors no change and picks no best. `metric` is the
/// `ChallengeMetric` name
pub fn challenge_is_neutral(metric: &str) -> bool {
    matches!(metric, "DamageTaken" | "EffectCount" | "EffectStacks")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BestOccurrence {
    /// 1-based
    pub number: u16,
    pub value: i64,
    pub per_second: Option<f32>,
}
