mod applied;
mod cast;
mod hit;
mod removed;

use crate::effects::active::LogNames;
use crate::effects::{ActiveEffect, DefId, EffectKey, EffectTracker, alerts};
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::EntityRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::effects) enum StartedBy {
    Applied,
    Removed,
    Cast,
    /// Damage or healing
    Hit,
    /// A later line shows it is on, but the log has no start: no alert, it did not start just now
    Missed,
}

#[derive(Debug, Clone, Copy)]
pub(in crate::effects) struct Start {
    pub(in crate::effects) by: StartedBy,
    /// The effect or ability: its icon is the one shown when the definition names none
    pub(in crate::effects) game_id: i64,
    pub(in crate::effects) source: EntityRef,
    pub(in crate::effects) holder: EntityRef,
    /// When the caster holds it
    pub(in crate::effects) cast_target_id: Option<i64>,
    pub(in crate::effects) ability: Name,
    pub(in crate::effects) effect: Name,
    pub(in crate::effects) at: GameTime,
    pub(in crate::effects) charges: Option<u8>,
}

impl EffectTracker {
    /// The one way an effect comes on. False when nothing started or was refreshed
    pub(in crate::effects) fn start(&mut self, def_id: DefId, start: Start) -> bool {
        let Start { by, at, charges, .. } = start;
        let def = self.definitions.def(def_id);
        let names = LogNames {
            source: start.source.name,
            target: start.holder.name,
            ability: start.ability,
            effect: start.effect,
        };
        let is_republic = self.players.is_republic(start.source.id);
        let announced = by != StartedBy::Missed;
        let key = EffectKey::for_scope(def_id, def.refresh_scope, start.source.id, start.holder.id);
        if def.is_alert && announced {
            if self.timing.may_start(key, def, at) {
                self.cues
                    .push(alerts::instant(def, is_republic, at, names, charges.unwrap_or(1)));
            }
            return false;
        }

        let duration = self.timing.duration(def, &self.players, start.source.id, at);
        let existing = self.active_effects.get_mut(&key);
        // Only while in base duration: in the ready state a trigger is a fresh activation.
        if def.ignore_refreshes && existing.as_ref().is_some_and(|e| e.is_in_base_duration(def, at)) {
            return false;
        }
        if announced && !self.timing.may_start(key, def, at) {
            return false;
        }
        if let Some(existing) = existing.filter(|_| by != StartedBy::Removed) {
            existing.refresh(at, duration);
            if let Some(charges) = charges {
                existing.set_stacks(charges);
            }
            existing.move_to(start.holder, def);
            existing.cast_target_id = start.cast_target_id;
        } else {
            let holders = (start.source.id, start.holder.id);
            let game_id = start.game_id as u64;
            let mut effect = ActiveEffect::from_definition(def, game_id, is_republic, holders, names, at, duration);
            effect.cast_target_id = start.cast_target_id;
            if let Some(charges) = charges {
                effect.set_stacks(charges);
            }
            self.active_effects.insert(key, effect);
        }
        if announced {
            self.cues
                .extend(alerts::on_apply(def, is_republic, at, names, charges.unwrap_or(1)));
        }
        true
    }
}
