use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::clock::EngineClock;
use super::{Engine, Opening};
use crate::encounter::summary::EncounterSummary;
use crate::log::Position;
use crate::state::SessionCache;
use crate::state::cache::SessionState;

/// An engine right after a pull ended, and the line it goes on from. The next pull is not in it: its timers, effects and
/// challenges come from reading its lines.
#[doc(hidden)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub position: Position,
    /// When the log's first line was written, to tell logs apart
    pub log_started: Option<NaiveDateTime>,
    /// `starts_combat` of an `Opening::ThisLine`: the line at `position` has ended a pull already
    reopens: Option<bool>,
    clock: EngineClock,
    /// The area whose definitions are loaded: one without any keeps those of the area before it
    loaded_area: i64,
    session: SessionState,
}

impl Checkpoint {
    /// How many pulls ended before it: the next one's encounter id and its file's number
    pub fn pulls(&self) -> u32 {
        self.session.encounter_id() as u32
    }
}

impl Engine {
    /// Right after the step that closed a pull. `position` is that step's line for `Opening::ThisLine`, else the line
    /// after it.
    #[doc(hidden)]
    pub fn checkpoint(&self, opening: Opening, position: Position, log_started: Option<NaiveDateTime>) -> Checkpoint {
        Checkpoint {
            position,
            log_started,
            reopens: match opening {
                Opening::NextLine => None,
                Opening::ThisLine { starts_combat } => Some(starts_combat),
            },
            clock: self.clock.clone(),
            loaded_area: self.encounters.as_ref().map_or(0, |part| part.loaded_area()),
            session: self.cache.state(),
        }
    }

    /// For a new engine, with its encounters and effects already set. The next line to push is the one at the
    /// checkpoint's position. `fights`: all that ended before it
    #[doc(hidden)]
    pub fn resume(&mut self, checkpoint: Checkpoint, fights: Vec<EncounterSummary>) {
        let Checkpoint {
            position: _,
            log_started: _,
            reopens,
            clock,
            loaded_area,
            session,
        } = checkpoint;
        self.reopens = reopens;
        self.clock = clock;
        self.cache = SessionCache::from_state(session, fights);
        let cache = &mut self.cache;
        let area_id = cache.current_area.area_id;

        // Loading definitions arms the area's timer start again
        let timer_start_fired = cache.timer_start_fired;
        if let Some(part) = &mut self.encounters {
            part.enter_area(loaded_area, cache);
            part.enter_area(area_id, cache);
        }
        cache.timer_start_fired = timer_start_fired;
        if area_id != 0 {
            self.resume = None;
        }
        self.brief_effects();
        self.brief_timers();
    }

    /// For an effect tracker that did not see the lines so far
    pub(super) fn brief_effects(&mut self) {
        let cache = &self.cache;
        let Some(effects) = &mut self.effects else { return };
        let disciplines = cache.player_disciplines.iter().map(|(id, p)| (*id, p.discipline_id));
        effects.resume_in(cache.current_area.area_id, disciplines);
        if let Some((id, discipline_id)) = known_player(cache) {
            effects.set_player_context(id, discipline_id);
        }
    }

    /// For timers that did not see the lines so far
    pub(super) fn brief_timers(&mut self) {
        if let Some(part) = &mut self.encounters
            && let Some((id, discipline_id)) = known_player(&self.cache)
        {
            part.timers.set_player_context(id, discipline_id);
        }
    }
}

/// Who logs, and their discipline: 0 if the log has not said it
fn known_player(cache: &SessionCache) -> Option<(i64, i64)> {
    let id = cache.player.id;
    let discipline_id = cache.player_disciplines.get(&id).map_or(0, |p| p.discipline_id);
    cache.player_initialized.then_some((id, discipline_id))
}
