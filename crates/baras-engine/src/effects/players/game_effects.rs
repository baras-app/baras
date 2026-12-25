use std::collections::HashMap;

use baras_types::{EffectSelector, RunningEffects};

use crate::effects::EffectTracker;
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::Signal;

/// Applied over itself, an effect logs the removal of its old instance up to this long after the application
const OLD_INSTANCE_MS: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    effect_id: i64,
    source_id: i64,
    holder_id: i64,
}

#[derive(Debug)]
struct GameEffect {
    name: Name,
    stacks: u8,
    ended_at: Option<GameTime>,
    /// While it was on, and the removal of its old instance is still to come
    applied_again_at: Option<GameTime>,
}

impl GameEffect {
    fn end(&mut self, at: GameTime) {
        let applied_again = self.applied_again_at.take();
        if applied_again.is_none_or(|again| (at - again).num_milliseconds() > OLD_INSTANCE_MS) {
            self.ended_at.get_or_insert(at);
        }
    }
}

/// The game effects that conditions ask about, on everyone, whether or not a definition shows them
#[derive(Debug, Default)]
pub(in crate::effects) struct GameEffects {
    seen: HashMap<Key, GameEffect>,
    /// The moment conditions are asked about
    pub(in crate::effects) now: GameTime,
}

impl GameEffects {
    fn applied(&mut self, key: Key, name: Name, stacks: u8, at: GameTime) {
        self.seen
            .retain(|_, effect| effect.ended_at.is_none_or(|ended| ended >= at));
        let was_on = (self.seen.get(&key)).is_some_and(|effect| effect.ended_at.is_none());
        let effect = GameEffect {
            name,
            stacks,
            ended_at: None,
            applied_again_at: was_on.then_some(at),
        };
        self.seen.insert(key, effect);
    }

    /// Also shows one that was applied before the log began
    fn stacks_changed(&mut self, key: Key, name: Name, stacks: u8, at: GameTime) {
        match self.seen.get_mut(&key) {
            Some(effect) if effect.ended_at.is_none_or(|ended| ended == at) => effect.stacks = stacks,
            _ => self.applied(key, name, stacks, at),
        }
    }

    fn removed(&mut self, key: Key, local_id: Option<i64>, at: GameTime) {
        if key.source_id != 0 {
            if let Some(effect) = self.seen.get_mut(&key) {
                effect.end(at);
            }
            return;
        }
        // The caster is gone, so of several it is not the local player's
        let mut on: Vec<_> = (self.seen.iter_mut())
            .filter(|(k, effect)| {
                k.effect_id == key.effect_id && k.holder_id == key.holder_id && effect.ended_at.is_none()
            })
            .collect();
        let is_only = on.len() == 1;
        for (k, effect) in &mut on {
            if is_only || Some(k.source_id) != local_id {
                effect.end(at);
            }
        }
    }

    /// The game does not log what death takes away
    fn holder_died(&mut self, holder_id: i64) {
        self.seen.retain(|key, _| key.holder_id != holder_id);
    }

    pub(in crate::effects) fn clear(&mut self) {
        self.seen.clear();
    }
}

impl RunningEffects for GameEffects {
    fn stacks_on(&self, holder: i64, effects: &[EffectSelector], source: Option<i64>) -> Option<u8> {
        (self.seen.iter())
            .filter(|(key, effect)| {
                key.holder_id == holder
                    && source.is_none_or(|source| key.source_id == source)
                    // A buff used up is removed on the line before what it changed, with the same timestamp
                    && effect.ended_at.is_none_or(|ended| ended == self.now)
                    && (effects.iter()).any(|s| s.matches(key.effect_id as u64, Some(effect.name.as_str())))
            })
            .map(|(_, effect)| effect.stacks)
            .max()
    }
}

impl EffectTracker {
    /// Before anything else reads the line
    pub(in crate::effects) fn note_game_effects(&mut self, signal: &Signal) {
        let game_effects = &mut self.players.game_effects;
        game_effects.now = signal.timestamp();
        let (Signal::EffectApplied {
            effect_id,
            effect_name,
            source,
            target,
            timestamp,
            ..
        }
        | Signal::EffectRemoved {
            effect_id,
            effect_name,
            source,
            target,
            timestamp,
            ..
        }
        | Signal::EffectChargesChanged {
            effect_id,
            effect_name,
            source,
            target,
            timestamp,
            ..
        }) = signal
        else {
            if let Signal::EntityDeath { entity, .. } = signal {
                game_effects.holder_died(entity.id);
            }
            return;
        };
        if target.id == 0 || !self.definitions.asks_about(*effect_id as u64, effect_name.as_str()) {
            return;
        }
        let key = Key {
            effect_id: *effect_id,
            source_id: source.id,
            holder_id: target.id,
        };
        match signal {
            Signal::EffectApplied { charges, .. } => {
                game_effects.applied(key, *effect_name, charges.unwrap_or(1), *timestamp);
            }
            Signal::EffectChargesChanged { charges, .. } => {
                game_effects.stacks_changed(key, *effect_name, *charges, *timestamp);
            }
            _ => game_effects.removed(key, self.players.local_id, *timestamp),
        }
    }
}
