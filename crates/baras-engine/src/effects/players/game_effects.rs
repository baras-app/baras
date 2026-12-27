use std::collections::HashMap;

use baras_types::{AbilitySelector, EffectSelector, RunningEffects};

use super::health::{Health, Kill};
use super::uses::Uses;
use crate::effects::EffectTracker;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::Signal;

/// Applied over itself, an effect logs the removal of its old instance up to this long after the application
const OLD_INSTANCE_MS: i64 = 1000;
/// Without a line at 0 health before it, a death is logged up to this long after the effects it took away
const DEATH_MS: i64 = 100;
/// Zoning in, the game logs what is on the player again, some of it up to this long before the area line
const ZONE_IN_MS: i64 = 500;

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
    applied_at: GameTime,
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

/// An effect that was on someone who died
#[derive(Debug)]
pub(in crate::effects) struct DiedWith {
    pub(in crate::effects) holder_id: i64,
    pub(in crate::effects) source_id: i64,
    effect_id: i64,
    name: Name,
}

impl DiedWith {
    pub(in crate::effects) fn is_any_of(&self, effects: &[EffectSelector]) -> bool {
        (effects.iter()).any(|s| s.matches(self.effect_id as u64, Some(self.name.as_str())))
    }
}

/// A cast that did not finish
#[derive(Debug)]
pub(in crate::effects) struct CutShort {
    pub(in crate::effects) player_id: i64,
    ability_id: i64,
    name: Name,
}

impl CutShort {
    pub(in crate::effects) fn is_any_of(&self, abilities: &[AbilitySelector]) -> bool {
        (abilities.iter()).any(|s| s.matches(self.ability_id as u64, Some(self.name.as_str())))
    }
}

/// The game effects that conditions ask about, on everyone, whether or not a definition shows them. With the health and
/// the abilities they ask about
#[derive(Debug, Default)]
pub(in crate::effects) struct GameEffects {
    seen: HashMap<Key, GameEffect>,
    /// In this batch of signals
    died_with: Vec<DiedWith>,
    /// By the line that is read
    cut_short: Option<CutShort>,
    pub(in crate::effects) kill: Option<Kill>,
    pub(in crate::effects) health: Health,
    uses: Uses,
    /// The moment conditions are asked about
    pub(in crate::effects) now: GameTime,
}

impl GameEffects {
    pub(in crate::effects) fn begin_batch(&mut self) {
        self.died_with.clear();
        self.cut_short = None;
    }

    pub(in crate::effects) fn died_with(&self) -> &[DiedWith] {
        &self.died_with
    }

    pub(in crate::effects) fn cut_short(&self) -> Option<&CutShort> {
        self.cut_short.as_ref()
    }

    fn applied(&mut self, key: Key, name: Name, stacks: u8, at: GameTime) {
        self.seen
            .retain(|_, effect| (effect.ended_at).is_none_or(|ended| (at - ended).num_milliseconds() <= DEATH_MS));
        let was_on = (self.seen.get(&key)).is_some_and(|effect| effect.ended_at.is_none());
        let effect = GameEffect {
            name,
            stacks,
            applied_at: at,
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

    /// What death takes from the local player is logged as removed, the rest stays on. Of others it is not all logged
    fn holder_died(&mut self, holder_id: i64, is_local: bool, at: GameTime) {
        self.health.forget(holder_id);
        let died_with = &mut self.died_with;
        self.seen.retain(|key, effect| {
            if key.holder_id != holder_id {
                return true;
            }
            if (effect.ended_at).is_none_or(|ended| (at - ended).num_milliseconds() <= DEATH_MS) {
                died_with.push(DiedWith {
                    holder_id,
                    source_id: key.source_id,
                    effect_id: key.effect_id,
                    name: effect.name,
                });
            }
            is_local
        });
    }

    pub(in crate::effects) fn area_changed(&mut self, at: GameTime) {
        self.seen
            .retain(|_, effect| (at - effect.applied_at).num_milliseconds() <= ZONE_IN_MS);
        self.health.clear();
        self.uses.clear();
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

    fn has_used(&self, player: i64, abilities: &[AbilitySelector], within_secs: f32) -> bool {
        self.uses.has_used(player, abilities, within_secs, self.now)
    }

    fn health_percent(&self, holder: i64) -> Option<f32> {
        self.health.percent(holder, self.now)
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
        | Signal::EffectStacksChanged {
            effect_id,
            effect_name,
            source,
            target,
            timestamp,
            ..
        }) = signal
        else {
            match signal {
                Signal::EntityDeath { entity, timestamp, .. } => {
                    let is_local = self.players.local_id == Some(entity.id);
                    game_effects.holder_died(entity.id, is_local, *timestamp);
                }
                Signal::AbilityActivated {
                    ability_id,
                    ability_name,
                    source,
                    timestamp,
                    ..
                } if source.kind == EntityKind::Player
                    && (self.definitions).asks_ability(*ability_id as u64, ability_name.as_str()) =>
                {
                    game_effects
                        .uses
                        .used(source.id, *ability_id, *ability_name, *timestamp);
                }
                Signal::AbilityFailed {
                    ability_id,
                    source,
                    timestamp,
                } => {
                    let name = game_effects.uses.cut_short(source.id, *ability_id, *timestamp);
                    game_effects.cut_short = name.map(|name| CutShort {
                        player_id: source.id,
                        ability_id: *ability_id,
                        name,
                    });
                }
                _ => {}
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
            Signal::EffectApplied { stacks, .. } => {
                game_effects.applied(key, *effect_name, stacks.unwrap_or(1), *timestamp);
            }
            Signal::EffectStacksChanged { stacks, .. } => {
                game_effects.stacks_changed(key, *effect_name, *stacks, *timestamp);
            }
            _ => game_effects.removed(key, self.players.local_id, *timestamp),
        }
    }
}
