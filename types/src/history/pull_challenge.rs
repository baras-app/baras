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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BestOccurrence {
    /// 1-based window number
    pub number: u16,
    pub value: i64,
    pub per_second: Option<f32>,
}
