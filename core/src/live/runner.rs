use super::ticks::LiveTicks;
use crate::combat_log::CombatEvent;
use crate::context::GameTime;
use crate::engine::{Effects, Encounters, Engine, Step};

/// Called with the engine as the step left it
pub(super) type OnStep<'a> = &'a mut dyn FnMut(&Engine, Step);

/// The engine of the log played now, and its ticks
pub(super) struct Runner {
    pub engine: Engine,
    /// Logs opened so far; a replay has none
    pub logs: u32,
    encounters: Option<Encounters>,
    effects: Option<Effects>,
    ticks: LiveTicks,
}

impl Runner {
    pub fn new(encounters: Option<Encounters>, effects: Option<Effects>) -> Self {
        Self {
            engine: engine(&encounters, &effects),
            logs: 0,
            encounters,
            effects,
            ticks: LiveTicks::default(),
        }
    }

    pub fn restart(&mut self) {
        self.engine = engine(&self.encounters, &self.effects);
        self.ticks = LiveTicks::default();
        self.logs += 1;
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
