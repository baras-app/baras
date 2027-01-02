//! The list itself lives in the frontend's `tips.rs`

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipState {
    pub dismissed: Vec<String>,
    /// Local `YYYY-MM-DD`; empty = never
    pub last_day: String,
    pub last_tip: String,
}
