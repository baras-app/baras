//! What the history file of the log before says about where a new one starts

use std::path::Path;

use chrono::NaiveDateTime;

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use super::time::ISO;
use crate::combat_log::CombatEvent;
use crate::engine::{AreaResume, GameTime};
use crate::game_data::effect_type_id;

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
    let unrecorded_between = std::fs::read_dir(log_path.parent()?).ok()?.any(|e| {
        e.is_ok_and(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("combat_") && n > history.filename.as_str() && n < log_name)
                && e.metadata().is_ok_and(|m| m.len() > 0)
        })
    });
    if unrecorded_between {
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

/// For a finished log, read whole: the previous log's name and the entry lines this one never got, dated like its
/// first line. None when it has its own entry, or nothing in it proves the player still was there.
pub fn entry_before(log_path: &Path, events: &[CombatEvent]) -> Option<(String, [CombatEvent; 2])> {
    let enters_area = |e: &CombatEvent| e.effect.type_id == effect_type_id::AREAENTERED;
    let first = events.first().filter(|e| !enters_area(e))?;
    let mut resume = area_resume_for(log_path)?;
    let entry = events
        .iter()
        .take_while(|e| !enters_area(e))
        .find_map(|e| resume.entry_events(e))?
        .ok()?;
    let entry = entry.map(|line| CombatEvent {
        line_number: first.line_number,
        timestamp: first.timestamp,
        ..line
    });
    Some((resume.previous_log().to_owned(), entry))
}
