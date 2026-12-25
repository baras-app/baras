//! Abandoned parses are not recorded; the frontend derives every aggregate from these rows

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DummyRow {
    pub filename: String,
    /// Only when the file still exists on disk
    pub path: Option<String>,
    /// Row key within the log
    pub start_ms: i64,
    /// For "open in Data Explorer"
    pub encounter_id: u64,
    pub character: String,
    pub timestamp: String,
    /// Empty when unknown
    pub server: String,
    pub game_version: String,
    /// 0 when not recorded
    pub dummy_hp: i64,
    pub duration_seconds: i64,
    pub discipline: Option<String>,
    /// "Tank" | "Healer" | "Dps"
    pub role: Option<String>,
    pub role_icon: Option<String>,
    pub discipline_icon: Option<String>,
    /// 8.0+
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    pub dps: i64,
    pub apm: f32,
    /// 0-100
    pub crit_pct: f32,
    /// 0-100
    pub crit_damage_pct: f32,
    /// Set at query time; None when the table can't be had or the discipline isn't rated
    #[serde(default)]
    pub dps_pct: Option<u8>,
    /// `PullMeta::excluded`; set at query time
    #[serde(default)]
    pub hidden: bool,
}
