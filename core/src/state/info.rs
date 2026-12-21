use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AreaInfo {
    pub area_name: String,
    pub area_id: i64,
    pub difficulty_id: i64,
    pub difficulty_name: String,
    /// Server code from the log, e.g. `he3000` (see `game_data::server_name`)
    #[serde(default)]
    pub server: String,
    pub entered_at: Option<NaiveDateTime>,
    /// For per-encounter Parsely uploads
    pub entered_at_line: Option<u64>,
    /// Incremented on every area transition (even re-entering the same area); marks encounter history phase boundaries.
    pub generation: u64,
}
