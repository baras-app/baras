//! What the history file of the log before says about where a new one starts

use std::path::Path;

use chrono::NaiveDateTime;

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use super::time::ISO;
use baras_engine::game_data::effect_type_id;
use baras_engine::log::comes_right_after;
use baras_engine::{AreaResume, CombatEvent, GameTime};

const ROAMING_SINCE: u32 = 8;

/// None unless its history recorded both, or when a log without history sits in between (the player may
/// have moved on in it).
pub fn area_resume_for(log_path: &Path) -> Option<AreaResume> {
    let log_name = log_path.file_name()?.to_str()?;
    let current = history_file_name(log_name);
    let dir = history_dir().ok()?;
    let previous = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("combat_") && n.ends_with(".json") && *n < current)
        .max()?;
    let history = LogHistory::load(&dir.join(previous)).ok()?.history;
    if !comes_right_after(log_path, &history.filename) {
        return None;
    }
    let visit = match history.continuity.roaming {
        Some(roaming) => roaming,
        None => history
            .visits
            .last()
            .filter(|v| v.prefix != 0 || history.version >= ROAMING_SINCE)?
            .clone(),
    };
    let last_seen = history
        .pulls
        .iter()
        .filter_map(|p| p.end_time.as_deref())
        .chain(std::iter::once(visit.entered.as_str()))
        .filter_map(|t| NaiveDateTime::parse_from_str(t, ISO).ok())
        .max()?;
    Some(AreaResume::new(
        history.filename,
        visit,
        history.player?.into(),
        GameTime::from_log(last_seen),
    ))
}

/// `AreaResume::entry_before` with the name of the log before
pub fn entry_before(log_path: &Path, events: &[CombatEvent]) -> Option<(String, [CombatEvent; 2])> {
    // Spares nearly every log the search in the history
    if events.first()?.effect.type_id == effect_type_id::AREAENTERED {
        return None;
    }
    let resume = area_resume_for(log_path)?;
    let previous = resume.previous_log().to_owned();
    Some((previous, resume.entry_before(events)?))
}
