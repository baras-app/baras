//! What the history file of the log before says about where a new one starts

use std::borrow::Borrow;
use std::path::Path;

use super::history_dir;
use super::store::{LogHistory, history_file_name};
use baras_engine::game_data::effect_type_id;
use baras_engine::log::comes_right_after;
use baras_engine::{AreaResume, CombatEvent, GameTime, Log};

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
        .filter_map(GameTime::from_iso)
        .max()?;
    Some(AreaResume::new(
        history.filename,
        visit,
        history.player?.into(),
        last_seen,
    ))
}

/// `AreaResume::entry_before` with the name of the log before
pub fn entry_before<E: Borrow<CombatEvent>>(
    log_path: &Path,
    events: impl IntoIterator<Item = E>,
) -> Option<(String, [CombatEvent; 2])> {
    let mut events = events.into_iter().peekable();
    // Spares nearly every log the search in the history
    if events.peek()?.borrow().effect.type_id == effect_type_id::AREAENTERED {
        return None;
    }
    let resume = area_resume_for(log_path)?;
    let previous = resume.previous_log().to_owned();
    Some((previous, resume.entry_before(events)?))
}

/// `entry_before` by what is in the log now, for whoever reads it from its first line without the parse worker
pub fn entry_at_start(log_path: &Path) -> Option<(String, [CombatEvent; 2])> {
    let events = Log::open(log_path).ok()?.events().ok()?;
    entry_before(log_path, events.map_while(Result::ok))
}
