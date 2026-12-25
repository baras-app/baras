use super::adjust::ModifierAdjustment;
use super::matching;
use crate::effects::active::{keyed_or_single_instance, single_instance_group};
use crate::effects::starts::{Start, StartedBy};
use crate::effects::{DefId, EffectKey, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::{Party, Signal};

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

            let needs_duration = def.is_refreshed_on_modify || def.modifiers.iter().any(|m| m.refill_duration);
            let duration = if needs_duration {
                self.timing.duration(def, timestamp)
            } else {
                None
            };
            let icds: Vec<Option<f32>> = def.modifiers.iter().map(|m| self.timing.icd(m, timestamp)).collect();

            if let Some(effect) = keyed_or_single_instance(&mut self.active_effects, &key, &group, target.id) {
                let old_stacks = effect.stacks;
                effect.set_stacks(charges);

                if def.is_refreshed_on_modify
                    && let Some(dur) = duration
                {
                    effect.refresh_duration(timestamp, dur);
                }

                if !def.modifiers.is_empty() {
                    let modifier_count = def.modifiers.len();
                    effect.ensure_modifier_icd(modifier_count);

                    for (mod_idx, modifier) in def.modifiers.iter().enumerate() {
                        if !matching::matches_self_charges(&modifier.trigger, old_stacks, charges) {
                            continue;
                        }
                        let adj = ModifierAdjustment::new(modifier, mod_idx, timestamp, 1.0, icds[mod_idx]);
                        if !effect.modifier_icd_ready(mod_idx, adj.icd_secs, adj.icd_from_application, timestamp) {
                            continue;
                        }
                        effect.modifier_last_proc[mod_idx] = Some(timestamp);
                        effect.apply_modifier(&adj, duration, true);
                        if adj.cancel {
                            break;
                        }
                    }
                }
            } else if def.single_instance_per_target
                && def.is_effect_applied_trigger()
                && !def.is_alert
                && self.players.matches_filters(&ctx, def, source, target)
            {
                // Untracked: the apply predates the log. ModifyCharges carries the true caster, so create the instance
                // here with correct credit and a full duration for refreshes/RemoveEffect to correct. matches_filters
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

    pub(in crate::effects) fn evaluate_modifiers(&mut self, signals: &[Signal]) {
        if !self.definitions.has_modifiers() {
            return;
        }
        for s in signals {
            if let Signal::EffectApplied {
                effect_id,
                target,
                charges: Some(charges @ 1..),
                ..
            } = s
            {
                self.last_seen_charges
                    .entry((*effect_id, target.id))
                    .or_insert(*charges);
            }
        }

        let mut charge_snapshots: Vec<((i64, i64), u8, u8)> = Vec::new();
        for s in signals {
            if let Signal::EffectChargesChanged {
                effect_id,
                target,
                charges,
                ..
            } = s
            {
                let key = (*effect_id, target.id);
                let old = self.last_seen_charges.get(&key).copied().unwrap_or(*charges);
                charge_snapshots.push((key, old, *charges));
                self.last_seen_charges.insert(key, *charges);
            }
        }

        let mut adjustments: Vec<(EffectKey, ModifierAdjustment)> = Vec::new();

        for (key, effect) in &self.active_effects {
            // timer_expired is an interpolated estimate: a log event can still prove the effect alive.
            if effect.is_removed() {
                continue;
            }
            let def = self.definitions.def(key.def);
            if def.modifiers.is_empty() {
                continue;
            }

            for (mod_idx, modifier) in def.modifiers.iter().enumerate() {
                let mut hits: Vec<matching::Hit> = Vec::new();
                matching::collect_hits(
                    &modifier.trigger,
                    modifier.requires_crit,
                    effect.target_entity_id,
                    signals,
                    &charge_snapshots,
                    &mut hits,
                );

                for hit in hits {
                    let icd = self.timing.icd(modifier, hit.at);
                    adjustments.push((*key, ModifierAdjustment::new(modifier, mod_idx, hit.at, hit.scale, icd)));
                }
            }
        }

        for (key, adj) in adjustments {
            let refill_dur = if adj.refill_duration {
                self.timing.duration(self.definitions.def(key.def), adj.at)
            } else {
                None
            };

            let Some(effect) = self.active_effects.get_mut(&key) else {
                continue;
            };
            if effect.is_removed() || (effect.is_timer_expired() && effect.expires_at.is_some_and(|e| e < adj.at)) {
                continue;
            }
            let modifier_count = self.definitions.def(key.def).modifiers.len();
            effect.ensure_modifier_icd(modifier_count);

            if !effect.modifier_icd_ready(adj.mod_idx, adj.icd_secs, adj.icd_from_application, adj.at) {
                continue;
            }

            effect.modifier_last_proc[adj.mod_idx] = Some(adj.at);
            effect.apply_modifier(&adj, refill_dur, true);
        }
    }
}
