//! Contract for parse-worker output; both sides serialize with these exact types.

use baras_types::history::{AreaSeen, InstanceVisit, LogContinuity, TimerStart};
use serde::{Deserialize, Serialize};

use baras_engine::fight::PlayerInfo;
use baras_engine::fight::summary::FinishedFight;
use baras_engine::{AreaView, Checkpoint, Engine, GameTime, Name, PlayerView};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkerPlayerInfo {
    pub name: String,
    pub class_name: String,
    pub discipline_name: String,
    pub entity_id: i64,
}

impl WorkerPlayerInfo {
    /// Class and discipline only as logged
    fn of(engine: &Engine) -> Self {
        let Some(player) = engine.player() else {
            return Self::default();
        };
        let confirmed = engine.player_confirmed();
        let logged = |name: &str, is_logged: bool| if is_logged { name.to_string() } else { String::new() };
        Self {
            name: player.name.to_string(),
            class_name: logged(player.class_name, confirmed),
            discipline_name: logged(player.discipline_name, confirmed && !player.discipline_inferred),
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
    pub last_seen_at: Option<GameTime>,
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

impl From<PlayerView<'_>> for WorkerPlayerDiscipline {
    fn from(player: PlayerView<'_>) -> Self {
        Self {
            entity_id: player.id,
            name: player.name.to_string(),
            class_id: player.class_id,
            class_name: player.class_name.to_string(),
            discipline_id: player.discipline_id,
            discipline_name: player.discipline_name.to_string(),
            last_seen_at: player.last_seen_at,
            current_hp: player.hp,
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
            name: Name::new(&player.name),
            class_id: player.class_id,
            class_name: player.class_name,
            discipline_id: player.discipline_id,
            discipline_name: player.discipline_name,
            ..Self::default()
        }
    }
}

/// Controls exactly which AreaInfo fields are sent over IPC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkerAreaInfo {
    pub area_name: String,
    pub area_id: i64,
    pub difficulty_id: i64,
    pub difficulty_name: String,
    #[serde(default)]
    pub server: String,
    pub entered_at_line: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entered_at: Option<GameTime>,
}

impl From<AreaView<'_>> for WorkerAreaInfo {
    fn from(area: AreaView<'_>) -> Self {
        Self {
            area_name: area.name.to_string(),
            area_id: area.id,
            difficulty_id: area.difficulty_id.unwrap_or(0),
            difficulty_name: area.difficulty_name.to_string(),
            server: area.server.to_string(),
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
    pub encounters: Vec<FinishedFight>,
    pub player: WorkerPlayerInfo,
    pub area: WorkerAreaInfo,
    /// Player disciplines for all players in session (for Data Explorer enrichment).
    pub player_disciplines: Vec<WorkerPlayerDiscipline>,
    #[serde(default)]
    pub character_mismatch: bool,
    #[serde(default)]
    pub missing_area: bool,
    #[serde(default)]
    pub timer_starts: Vec<TimerStart>,
    #[serde(default)]
    pub visits: Vec<InstanceVisit>,
    #[serde(default)]
    pub continuity: LogContinuity,
    #[serde(default)]
    pub areas_seen: Vec<AreaSeen>,
    pub elapsed_ms: u128,
}

impl ParseWorkerOutput {
    /// Without a checkpoint
    pub fn of(engine: &Engine, event_count: usize) -> Self {
        Self {
            checkpoint: None,
            event_count,
            encounter_count: engine.fights().len(),
            encounters: engine.fights().to_vec(),
            player: WorkerPlayerInfo::of(engine),
            area: engine.area().map(WorkerAreaInfo::from).unwrap_or_default(),
            player_disciplines: engine.known_players().into_iter().map(Into::into).collect(),
            character_mismatch: engine.character_mismatch(),
            missing_area: engine.missing_area(),
            timer_starts: engine.run_starts().to_vec(),
            visits: engine.visits().to_vec(),
            continuity: engine.continuity(),
            areas_seen: engine.areas_seen().to_vec(),
            elapsed_ms: 0,
        }
    }

    /// Of a worker that has ended. One that failed says why on standard error
    pub fn from_process(ended: std::io::Result<std::process::Output>) -> Result<Self, String> {
        let output = ended.map_err(|e| format!("the parse worker did not start: {e}"))?;
        if !output.status.success() {
            return Err(failure(output.status, &output.stderr));
        }
        serde_json::from_slice(&output.stdout).map_err(|e| format!("the parse worker's answer is not readable: {e}"))
    }
}

pub fn failure(status: std::process::ExitStatus, stderr: &[u8]) -> String {
    format!("{} ({status})", String::from_utf8_lossy(stderr).trim())
}
