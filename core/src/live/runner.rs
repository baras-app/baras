use chrono::{NaiveDateTime, TimeDelta};

use crate::combat_log::CombatEvent;
use crate::context::GameTime;
use crate::engine::{Effects, Encounters, Engine, Step};

const TICK: TimeDelta = TimeDelta::milliseconds(100);

/// Called with the engine as the step left it
pub(super) type OnStep<'a> = &'a mut dyn FnMut(&Engine, Step);

/// The engine of the log played now, and its ticks
pub(super) struct Runner {
    pub engine: Engine,
    /// Logs opened so far; a replay has none
    pub logs: u32,
    encounters: Option<Encounters>,
    effects: Option<Effects>,
    ticked: Option<NaiveDateTime>,
}

impl Runner {
    pub fn new(encounters: Option<Encounters>, effects: Option<Effects>) -> Self {
        Self {
            engine: engine(&encounters, &effects),
            logs: 0,
            encounters,
            effects,
            ticked: None,
        }
    }

    pub fn restart(&mut self) {
        self.engine = engine(&self.encounters, &self.effects);
        self.ticked = None;
        self.logs += 1;
    }

    /// Runs the line at its own time, or at the last tick when that was later. Many lines can come at once, after the
    /// computer was busy for a moment: timers then still end between the lines they ended between in the game.
    pub fn line(&mut self, event: CombatEvent, on_step: OnStep<'_>) {
        let at = event.timestamp;
        while let Some(due) = self.ticked.map(|ticked| ticked + TICK).filter(|due| *due < at) {
            self.tick(GameTime::from_log(due), on_step);
        }
        let ticked = *self.ticked.get_or_insert(at);
        let step = self.engine.push_live(event, GameTime::from_log(ticked.max(at)));
        on_step(&self.engine, step);
    }

    pub fn tick(&mut self, now: GameTime, on_step: OnStep<'_>) {
        self.ticked = self.ticked.max(Some(now.naive()));
        let step = self.engine.tick(now);
        if !step.signals.is_empty() {
            on_step(&self.engine, step);
        }
    }

    pub fn finish(&mut self, on_step: OnStep<'_>) {
        let step = self.engine.finish();
        if !step.signals.is_empty() {
            on_step(&self.engine, step);
        }
    }
}

fn engine(encounters: &Option<Encounters>, effects: &Option<Effects>) -> Engine {
    let mut engine = Engine::new();
    if let Some(encounters) = encounters {
        engine = engine.with_encounters(encounters.clone());
    }
    if let Some(effects) = effects {
        engine = engine.with_effects(effects.clone());
    }
    engine
}
