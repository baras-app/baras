mod tick;

use crate::effects::active::{keyed_or_single_instance, single_instance_group};
use crate::effects::refresh::PendingRefreshes;
use crate::effects::{EffectKey, EffectTracker, TrackedPer};
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    pub(in crate::effects) fn handle_effect_removed(
        &mut self,
        effect_id: i64,
        effect_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
    ) {
        if self.players.local_id == Some(target.id) {
            self.timing.buffs.on_removed(effect_id);
        }

        let matching = self
            .definitions
            .find_matching(effect_id as u64, Some(effect_name.as_str()));
        let group = single_instance_group(&matching);
        for (def_id, def) in matching {
            let (id, name) = (effect_id as u64, Some(effect_name.as_str()));
            let is_start = def.trigger.matches_effect_applied(id, name) || def.trigger.is_about_stacks_of(id, name);
            if !is_start || def.tracking.outlives_removal {
                continue;
            }
            let key = EffectKey::new(def_id, def.tracked_per, source.id, target.id);
            if let Some(effect) = keyed_or_single_instance(&mut self.active_effects, &key, &group, target.id) {
                // DOT reapplication logs the old instance's RemoveEffect up to ~1s after ApplyEffect: ignore it.
                let since_refresh_ms = (timestamp - effect.last_refreshed_at).num_milliseconds();
                // One instance per caster that moved on: its old target losing it is not its end
                if since_refresh_ms > 1000 && effect.target_entity_id == target.id {
                    effect.confirm_removed(timestamp);
                }
            }
        }
    }

    pub(in crate::effects) fn handle_entity_death(&mut self, entity_id: i64) {
        for (key, effect) in self.active_effects.iter_mut() {
            if effect.target_entity_id != entity_id {
                continue;
            }
            let def = self.definitions.def(key.def);
            // A caster's one cooldown or lockout: whom it hit does not matter
            let is_casters = def.tracking.outlives_removal
                && def.tracked_per == TrackedPer::Source
                && effect.source_entity_id != entity_id;
            if !def.persist_past_death && !is_casters {
                effect.discard();
            }
        }
    }

    pub(in crate::effects) fn handle_combat_ended(&mut self) {
        self.pending = PendingRefreshes::default();

        for (key, effect) in self.active_effects.iter_mut() {
            if !self.definitions.def(key.def).track_outside_combat {
                effect.discard();
            }
        }
    }

    pub(in crate::effects) fn handle_area_change(&mut self) {
        self.pending = PendingRefreshes::default();
        self.timing.buffs.clear();
        self.timing.lockouts.clear();
        self.last_seen_stacks.clear();
        self.held_states.clear();
        self.players.game_effects.clear();

        for effect in self.active_effects.values_mut() {
            effect.discard();
        }
    }
}
