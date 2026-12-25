use serde::{Deserialize, Serialize};

use super::FightReport;
use baras_engine::{AreaView, Engine, PlayerView, Run};

/// summary.json
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogReport {
    pub schema_version: u32,
    pub engine_version: String,
    /// Two reports with the same `rules_version` and `definitions_hash` were read by the same rules
    pub rules_version: u32,
    pub definitions_hash: String,
    /// Whose log this is
    pub player: Option<LogPlayer>,
    /// Where the log ends
    pub area: Option<LogArea>,
    /// Lines the parser rejected: more than a handful means the log format changed
    pub unparsed_lines: u64,
    pub fights: Vec<FightReport>,
    pub runs: Vec<RunReport>,
}

/// An operation or flashpoint, up to its final kill or to where the group left it or the log stops
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    pub area_id: i64,
    /// From the definitions, always English
    pub name: String,
    pub difficulty_id: i64,
    pub difficulty: Option<String>,
    pub start: String,
    pub end: String,
    pub duration_ms: i64,
}

impl RunReport {
    pub fn new(run: &Run, engine: &Engine) -> Self {
        let mut areas = engine.areas_seen().iter();
        let area = areas.find(|a| a.area_id == run.area_id && a.difficulty_id == run.difficulty_id);
        Self {
            area_id: run.area_id,
            name: run.name.clone(),
            difficulty_id: run.difficulty_id,
            difficulty: area.map(|a| a.difficulty.clone()),
            start: run.started_at.iso(),
            end: run.ended_at.iso(),
            duration_ms: run.duration_ms,
        }
    }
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

impl From<&PlayerView<'_>> for LogPlayer {
    fn from(player: &PlayerView) -> Self {
        Self {
            id: player.id,
            name: player.name.to_string(),
        }
    }
}

impl From<&AreaView<'_>> for LogArea {
    fn from(area: &AreaView) -> Self {
        let named = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
        Self {
            id: area.id,
            name: area.name.to_string(),
            difficulty_id: area.difficulty_id,
            difficulty: named(area.difficulty_name),
            server: named(area.server),
        }
    }
}
