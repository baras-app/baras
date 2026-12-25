use chrono::{NaiveDateTime, TimeDelta};

use crate::engine::{Engine, Step};
use crate::game_time::GameTime;
use crate::log::CombatEvent;

const TICK: TimeDelta = TimeDelta::milliseconds(100);

/// Lets time pass for an `Engine` that reads a log being written. `on_step` sees the engine as each step left it.
#[derive(Debug, Default)]
pub struct LiveTicks {
    ticked: Option<NaiveDateTime>,
}

impl LiveTicks {
    /// Runs the line at its own time, or at the last tick when that was later. Many lines can come at once, after the
    /// computer was busy for a moment: timers then still end between the lines they ended between in the game.
    pub fn line(&mut self, engine: &mut Engine, event: CombatEvent, on_step: &mut dyn FnMut(&Engine, Step)) {
        let at = event.timestamp;
        while let Some(due) = self.ticked.map(|ticked| ticked + TICK).filter(|due| *due < at) {
            self.tick(engine, GameTime::from_log(due), on_step);
        }
        let ticked = *self.ticked.get_or_insert(at);
        let now = GameTime::from_log(ticked.max(at));
        let entry = engine.entry_lines(&event).into_iter().flatten();
        for line in entry.chain([event]) {
            let step = engine.push_live(line, now);
            on_step(engine, step);
        }
    }

    /// `on_step` is only called when something happened
    pub fn tick(&mut self, engine: &mut Engine, now: GameTime, on_step: &mut dyn FnMut(&Engine, Step)) {
        self.ticked = self.ticked.max(Some(now.naive()));
        let step = engine.tick(now);
        if !step.signals.is_empty() {
            on_step(engine, step);
        }
    }
}
