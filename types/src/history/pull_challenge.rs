use serde::{Deserialize, Serialize};

/// The log owner's own value on one challenge of a pull
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PullChallenge {
    pub name: String,
    pub value: i64,
    pub per_second: Option<f32>,
    /// Owner's best window, on per-occurrence challenges
    #[serde(default)]
    pub best_single: Option<BestOccurrence>,
    /// Neither more nor less is better (see `challenge_is_neutral`): no best
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false_ref")]
    pub neutral: bool,
}

/// A challenge whose metric may be good or bad depending on the fight (hits
/// taken, a debuff's applications or stacks): Compare colors no change and
/// picks no best. `metric` is the summary's `ChallengeMetric` name.
pub fn challenge_is_neutral(metric: &str) -> bool {
    matches!(metric, "DamageTaken" | "EffectCount" | "EffectStacks")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BestOccurrence {
    /// 1-based window number
    pub number: u16,
    pub value: i64,
    pub per_second: Option<f32>,
}
