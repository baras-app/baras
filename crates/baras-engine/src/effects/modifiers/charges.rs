use super::adjust::Proc;
use crate::effects::active::{keyed_or_single_instance, single_instance_group};
use crate::effects::starts::{Start, StartedBy};
use crate::effects::{DefId, EffectKey, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    pub(in crate::effects) fn handle_charges_changed(
        &mut self,
        effect_id: i64,
        effect_name: Name,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        charges: u8,
        encounter: &Fight,
    ) {
        if self.players.local_id == Some(target.id) {
            self.timing.buffs.on_charges_changed(effect_id, charges, timestamp);
        }

        let ctx = self.players.filter_ctx(encounter);

        let matching = self
            .definitions
            .find_matching(effect_id as u64, Some(effect_name.as_str()));
        let group = single_instance_group(&matching);
        let matching: Vec<DefId> = matching.into_iter().map(|(id, _)| id).collect();

        for def_id in matching {
            let def = self.definitions.def(def_id);
            let key = EffectKey::for_scope(def_id, def.refresh_scope, source.id, target.id);

            if let Some(effect) = keyed_or_single_instance(&mut self.active_effects, &key, &group, target.id) {
                let old_stacks = effect.stacks;
                if def.tracking.has_stacks {
                    effect.set_stacks(charges);
                }

                if def.is_refreshed_on_modify
                    && let Some(duration) =
                        (self.timing).duration(def, &self.players, effect.source_entity_id, timestamp, effect.buff_secs)
                {
                    effect.refresh_duration(timestamp, duration);
                }

                // A merged single instance keeps the original caster's key
                let key = EffectKey::for_scope(
                    def_id,
                    def.refresh_scope,
                    effect.source_entity_id,
                    effect.target_entity_id,
                );
                for (idx, modifier) in def.modifiers.iter().enumerate() {
                    let proc = Proc {
                        modifier: idx,
                        at: timestamp,
                        scale: if modifier.per_stack { charges.into() } else { 1.0 },
                        takes_back_cast: false,
                    };
                    if (modifier.trigger.as_ref()).is_some_and(|t| t.matches_self_charges_changed(old_stacks, charges))
                        && self
                            .players
                            .build_of(effect.source_entity_id)
                            .meets_all(&modifier.conditions)
                        && effect.proc(key, def, &mut self.timing, &self.players, &proc)
                        && modifier.cancel
                    {
                        break;
                    }
                }
            } else if def.single_instance_per_target
                && !def.is_alert
                && self.players.is_started_by(&ctx, def, source, target, |trigger| {
                    trigger.matches_effect_applied(effect_id as u64, Some(effect_name.as_str()))
                })
            {
                // Untracked: the apply predates the log. ModifyCharges carries the true caster, so create the instance
                // here with correct credit and a full duration for refreshes/RemoveEffect to correct. is_started_by
                // picks the local vs `_others` def, so the pair creates at most one instance.
                self.start(
                    def_id,
                    Start {
                        by: StartedBy::Missed,
                        game_id: effect_id,
                        source: source.into(),
                        holder: target.into(),
                        cast_target_id: None,
                        ability: ability_name,
                        effect: effect_name,
                        at: timestamp,
                        charges: Some(charges),
                    },
                );
            }
        }
    }
}
