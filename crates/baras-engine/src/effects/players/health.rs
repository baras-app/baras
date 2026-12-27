use std::collections::HashMap;

use crate::effects::EffectTracker;
use crate::game_data::effect_id;
use crate::game_time::GameTime;
use crate::log::{CombatEvent, Entity};
use crate::signal::Party;

/// Not said again for this long, it counts as unknown
const KNOWN_MS: i64 = 60_000;
/// A line's source often still has the health from before the lines above it, so for this long the last line that hit
/// it is believed instead
const BELIEVE_TARGET_MS: i64 = 2_000;
/// From this many on, the unknown ones are dropped
const PRUNE_FROM: usize = 256;

#[derive(Debug, Clone, Copy)]
struct Reading {
    who: Party,
    percent: f32,
    at: GameTime,
    is_target: bool,
}

/// Of everyone who is alive. The log has it on every line, as it is after the line
#[derive(Debug, Default)]
pub(in crate::effects) struct Health {
    known: HashMap<i64, Reading>,
    /// A line whose readings were not looked at yet
    pub(in crate::effects) heard_at: Option<GameTime>,
}

impl Health {
    fn note(&mut self, entity: &Entity, is_target: bool, at: GameTime) {
        let (current, max) = entity.health;
        if entity.id == 0 || max <= 0 {
            return;
        }
        if current <= 0 {
            self.forget(entity.id);
            return;
        }
        let is_better = |known: &Reading| known.is_target && (at - known.at).num_milliseconds() < BELIEVE_TARGET_MS;
        if !is_target && self.known.get(&entity.id).is_some_and(is_better) {
            return;
        }
        if self.known.len() >= PRUNE_FROM && !self.known.contains_key(&entity.id) {
            self.known
                .retain(|_, known| (at - known.at).num_milliseconds() < KNOWN_MS);
        }
        let reading = Reading {
            who: entity.into(),
            percent: (f64::from(current) * 100.0 / f64::from(max)) as f32,
            at,
            is_target,
        };
        self.known.insert(entity.id, reading);
    }

    pub(in crate::effects) fn percent(&self, entity_id: i64, now: GameTime) -> Option<f32> {
        (self.known.get(&entity_id))
            .filter(|known| (now - known.at).num_milliseconds() < KNOWN_MS)
            .map(|known| known.percent)
    }

    pub(in crate::effects) fn who(&self, entity_id: i64) -> Option<Party> {
        self.known.get(&entity_id).map(|known| known.who)
    }

    pub(super) fn forget(&mut self, entity_id: i64) {
        self.known.remove(&entity_id);
    }

    pub(super) fn clear(&mut self) {
        self.known.clear();
    }
}

/// From the Death line, which the signals leave out for someone already seen at 0 health
#[derive(Debug, Clone, Copy)]
pub(in crate::effects) struct Kill {
    pub(in crate::effects) by: i64,
    pub(in crate::effects) at: GameTime,
}

impl EffectTracker {
    /// What a line says beyond its signals. To be called before they are handled
    pub(crate) fn note_line(&mut self, event: &CombatEvent) {
        let game_effects = &mut self.players.game_effects;
        let is_kill = event.effect.id == effect_id::DEATH && event.source.id != 0;
        game_effects.kill = is_kill.then_some(Kill {
            by: event.source.id,
            at: event.timestamp,
        });
        if is_kill {
            game_effects.now = event.timestamp;
        }
        if self.definitions.asks_health() {
            game_effects.health.note(&event.source, false, event.timestamp);
            game_effects.health.note(&event.target, true, event.timestamp);
            game_effects.health.heard_at = Some(event.timestamp);
        }
    }
}
