//! Contract for parse-worker output; both sides serialize with these exact types.

use crate::context::{intern, resolve};
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::EncounterSummary;
use crate::engine::Checkpoint;
use crate::state::AreaInfo;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerPlayerInfo {
    pub name: String,
    pub class_name: String,
    pub discipline_name: String,
    pub entity_id: i64,
}

impl WorkerPlayerInfo {
    pub fn from_player(player: &PlayerInfo) -> Self {
        Self {
            name: resolve(player.name).to_string(),
            class_name: player.class_name.clone(),
            discipline_name: player.discipline_name.clone(),
            entity_id: player.id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerPlayerDiscipline {
    pub entity_id: i64,
    pub name: String,
    pub class_id: i64,
    pub class_name: String,
    pub discipline_id: i64,
    pub discipline_name: String,
    #[serde(default)]
    pub last_seen_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub current_hp: i32,
    #[serde(default)]
    pub max_hp: i32,
    #[serde(default)]
    pub discipline_inferred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durability: Option<f32>,
}

impl WorkerPlayerDiscipline {
    pub fn from_player(player: &PlayerInfo) -> Self {
        Self {
            entity_id: player.id,
            name: resolve(player.name).to_string(),
            class_id: player.class_id,
            class_name: player.class_name.clone(),
            discipline_id: player.discipline_id,
            discipline_name: player.discipline_name.clone(),
            last_seen_at: player.last_seen_at,
            current_hp: player.current_hp,
            max_hp: player.max_hp,
            discipline_inferred: player.discipline_inferred,
            item_rating: player.gear.item_rating,
            durability: player.gear.durability,
        }
    }
}

impl From<WorkerPlayerDiscipline> for PlayerInfo {
    fn from(player: WorkerPlayerDiscipline) -> Self {
        Self {
            id: player.entity_id,
            name: intern(&player.name),
            class_id: player.class_id,
            class_name: player.class_name,
            discipline_id: player.discipline_id,
            discipline_name: player.discipline_name,
            ..Self::default()
        }
    }
}

/// Controls exactly which AreaInfo fields are sent over IPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerAreaInfo {
    pub area_name: String,
    pub area_id: i64,
    pub difficulty_id: i64,
    pub difficulty_name: String,
    #[serde(default)]
    pub server: String,
    pub entered_at_line: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entered_at: Option<NaiveDateTime>,
}

impl WorkerAreaInfo {
    pub fn from_area(area: &AreaInfo) -> Self {
        Self {
            area_name: area.area_name.clone(),
            area_id: area.area_id,
            difficulty_id: area.difficulty_id,
            difficulty_name: area.difficulty_name.clone(),
            server: area.server.clone(),
            entered_at_line: area.entered_at_line,
            entered_at: area.entered_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseWorkerOutput {
    /// Where a log still being written goes on, right after the last pull that ended. None when none did (it is read
    /// from its first line then), and for `--summary-only`
    #[serde(default)]
    pub checkpoint: Option<Checkpoint>,
    pub event_count: usize,
    pub encounter_count: usize,
    pub encounters: Vec<EncounterSummary>,
    pub player: WorkerPlayerInfo,
    pub area: WorkerAreaInfo,
    /// Player disciplines for all players in session (for Data Explorer enrichment).
    pub player_disciplines: Vec<WorkerPlayerDiscipline>,
    #[serde(default)]
    pub character_mismatch: bool,
    #[serde(default)]
    pub missing_area: bool,
    #[serde(default)]
    pub timer_starts: Vec<baras_types::history::TimerStart>,
    #[serde(default)]
    pub visits: Vec<baras_types::history::InstanceVisit>,
    #[serde(default)]
    pub continuity: baras_types::history::LogContinuity,
    #[serde(default)]
    pub areas_seen: Vec<baras_types::history::AreaSeen>,
    pub elapsed_ms: u128,
}
