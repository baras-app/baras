//! Tip of the day progress (the list itself lives in the frontend's `tips.rs`)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipState {
    /// Ids of tips the user asked not to see again
    pub dismissed: Vec<String>,
    /// Local `YYYY-MM-DD` the last tip was shown; empty = never
    pub last_day: String,
    pub last_tip: String,
}
