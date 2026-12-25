use std::path::Path;

use super::ticks::LiveTicks;
use crate::engine::{AreaResume, Effects, Encounters, Engine, Settings, Step};
use crate::game_time::GameTime;
use crate::log::CombatEvent;

/// Called with the engine as the step left it
pub(super) type OnStep<'a> = &'a mut dyn FnMut(&Engine, Step);

/// The engine of the log played now, and its ticks
pub(super) struct Runner {
    pub engine: Engine,
    /// Logs opened so far; a replay has none
    pub logs: u32,
    /// For the next log's engine. It takes the settings from the one before
    encounters: Option<Encounters>,
    effects: Option<Effects>,
    ticks: LiveTicks,
}

impl Runner {
    pub fn new(encounters: Option<Encounters>, effects: Option<Effects>, settings: Settings) -> Self {
        Self {
            engine: engine(&encounters, &effects, settings),
            logs: 0,
            encounters,
            effects,
            ticks: LiveTicks::default(),
        }
    }

    /// `previous`: the log read until now, if the next one goes on right after it
    pub fn restart(&mut self, previous: Option<&Path>) {
        let resume = previous.and_then(|log| AreaResume::after(&self.engine, log));
        let engine = engine(&self.encounters, &self.effects, self.engine.settings().clone());
        let engine = match previous {
            Some(_) => engine.with_run_timer(self.engine.run_timer().clone()),
            None => engine,
        };
        self.engine = match resume {
            Some(resume) => engine.with_area_resume(resume),
            None => engine,
        };
        self.ticks = LiveTicks::default();
        self.logs += 1;
    }

    pub fn set_encounters(&mut self, encounters: Encounters) {
        self.engine.set_encounters(encounters.clone());
        self.encounters = Some(encounters);
    }

    pub fn set_effects(&mut self, effects: Effects) {
        self.engine.set_effects(effects.clone());
        self.effects = Some(effects);
    }

    pub fn line(&mut self, event: CombatEvent, on_step: OnStep<'_>) {
        self.ticks.line(&mut self.engine, event, on_step);
    }

    pub fn tick(&mut self, now: GameTime, on_step: OnStep<'_>) {
        self.ticks.tick(&mut self.engine, now, on_step);
    }

    pub fn finish(&mut self, on_step: OnStep<'_>) {
        let step = self.engine.finish();
        if !step.signals.is_empty() {
            on_step(&self.engine, step);
        }
    }
}

fn engine(encounters: &Option<Encounters>, effects: &Option<Effects>, settings: Settings) -> Engine {
    let mut engine = Engine::new().with_settings(settings);
    if let Some(encounters) = encounters {
        engine = engine.with_encounters(encounters.clone());
    }
    if let Some(effects) = effects {
        engine = engine.with_effects(effects.clone());
    }
    engine
}
