use serde::{Deserialize, Serialize};

use super::FightReport;
use crate::context::resolve;
use crate::encounter::PlayerInfo;
use crate::state::info::AreaInfo;

/// summary.json
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogReport {
    pub schema_version: u32,
    pub engine_version: String,
    /// Two reports with the same version and hash were read by the same rules
    pub definitions_hash: String,
    /// Whose log this is
    pub player: Option<LogPlayer>,
    /// Where the log ends
    pub area: Option<LogArea>,
    /// Lines the parser rejected: more than a handful means the log format changed
    pub unparsed_lines: u64,
    pub fights: Vec<FightReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogPlayer {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogArea {
    pub id: i64,
    pub name: String,
    pub difficulty_id: Option<i64>,
    pub difficulty: Option<String>,
    pub server: Option<String>,
}

impl LogPlayer {
    pub fn new(player: &PlayerInfo) -> Option<Self> {
        (player.id != 0).then(|| Self {
            id: player.id,
            name: resolve(player.name).to_string(),
        })
    }
}

impl LogArea {
    pub fn new(area: &AreaInfo) -> Option<Self> {
        let named = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
        (area.area_id != 0).then(|| Self {
            id: area.area_id,
            name: area.area_name.clone(),
            difficulty_id: Some(area.difficulty_id).filter(|id| *id != 0),
            difficulty: named(&area.difficulty_name),
            server: named(&area.server),
        })
    }
}
