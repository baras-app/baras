use baras_engine::GameTime;
use baras_engine::log::{LogContents, LogEntry, LogIndex, LogOwner};
use baras_types::history::AreaSeen;
use serde::{Deserialize, Serialize};

use super::{ENGINE_VERSION, LogArea, LogPlayer, SCHEMA_VERSION};

/// What `logs` prints
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FolderReport {
    pub schema_version: u32,
    pub engine_version: String,
    pub logs: Vec<ListedLog>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListedLog {
    pub file: String,
    pub size: u64,
    pub start: String,
    pub last_event: Option<String>,
    pub player: Option<LogPlayer>,
    pub areas: Vec<LogArea>,
}

impl From<&LogIndex> for FolderReport {
    fn from(index: &LogIndex) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            engine_version: ENGINE_VERSION.to_owned(),
            logs: index.logs().iter().map(ListedLog::from).collect(),
        }
    }
}

impl From<&LogEntry> for ListedLog {
    fn from(log: &LogEntry) -> Self {
        let iso = |at| GameTime::from_log(at).iso();
        let contents = log.contents.as_ref();
        Self {
            file: log.file_name().to_owned(),
            size: log.size,
            start: iso(log.started_at),
            last_event: contents.and_then(|contents| contents.last_event_at).map(iso),
            player: contents
                .and_then(|contents| contents.player.as_ref())
                .map(LogPlayer::from),
            areas: contents.map(visited).unwrap_or_default(),
        }
    }
}

fn visited(contents: &LogContents) -> Vec<LogArea> {
    let area = |area: &AreaSeen| LogArea {
        id: area.area_id,
        name: area.area_name.clone(),
        difficulty_id: Some(area.difficulty_id).filter(|id| *id != 0),
        difficulty: Some(area.difficulty.clone()).filter(|name| !name.is_empty()),
        server: contents.server.clone(),
    };
    contents.areas.iter().map(area).collect()
}

impl From<&LogOwner> for LogPlayer {
    fn from(player: &LogOwner) -> Self {
        Self {
            id: player.id,
            name: player.name.clone(),
        }
    }
}
