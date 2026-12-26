use super::adjust::Proc;
use super::matching::{ChargeSnapshot, Check, Holders};
use crate::effects::{EffectKey, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::signal::Signal;

/// Game effect, caster and holder
pub(in crate::effects) type ChargesKey = (i64, i64, i64);

#[derive(Debug, Clone, Copy)]
pub(in crate::effects) struct SeenCharges {
    pub(in crate::effects) count: u8,
    pub(in crate::effects) applied_at: Option<GameTime>,
}

impl EffectTracker {
    pub(in crate::effects) fn evaluate_modifiers(&mut self, signals: &[Signal], encounter: &Fight) {
        if !self.definitions.reads_signals() {
            return;
        }
        for s in signals {
            if let Signal::EffectApplied {
                effect_id,
                source,
                target,
                charges,
                timestamp,
                ..
            } = s
            {
                let key = (*effect_id, source.id, target.id);
                // Without a count it has one, but most effects never have more: only one seen to change is kept
                let has_count = charges.is_some_and(|count| count > 0);
                if has_count || self.last_seen_charges.contains_key(&key) {
                    let seen = SeenCharges {
                        count: charges.unwrap_or(1).max(1),
                        applied_at: Some(*timestamp),
                    };
                    self.last_seen_charges.insert(key, seen);
                }
            }
        }

        let mut charge_snapshots: Vec<ChargeSnapshot> = Vec::new();
        for s in signals {
            if let Signal::EffectChargesChanged {
                effect_id,
                source,
                target,
                charges,
                timestamp,
                ..
            } = s
            {
                let key = (*effect_id, source.id, target.id);
                let seen = self.last_seen_charges.entry(key).or_insert(SeenCharges {
                    count: *charges,
                    applied_at: None,
                });
                charge_snapshots.push(ChargeSnapshot {
                    key,
                    old: seen.count,
                    new: *charges,
                    is_part_of_apply: seen.applied_at == Some(*timestamp),
                });
                seen.count = *charges;
            }
        }

        let is_logged = |s: &Signal| matches!(s, Signal::EntityDeath { killer_id: Some(_), .. });
        let kill = (self.players.game_effects.kill.take()).filter(|_| !signals.iter().any(is_logged));

        let mut procs: Vec<(EffectKey, Proc)> = Vec::new();

        for (key, effect) in &self.active_effects {
            // timer_expired is an interpolated estimate: a log event can still prove the effect alive.
            if effect.is_removed() {
                continue;
            }
            let def = self.definitions.def(key.def);
            if def.modifiers.is_empty() {
                continue;
            }

            for (idx, modifier) in def.modifiers.iter().enumerate() {
                let Some(trigger) = &modifier.trigger else { continue };
                let mut hits = Check {
                    trigger,
                    modifier,
                    holders: Holders {
                        caster: effect.source_entity_id,
                        holder: effect.target_entity_id,
                    },
                    own_since: (self.players.local_id == Some(effect.source_entity_id))
                        .then_some(effect.last_refreshed_at),
                    signals,
                    charge_snapshots: &charge_snapshots,
                    kill,
                    players: &self.players,
                    encounter,
                }
                .hits();
                if hits.is_empty() {
                    continue;
                }
                let build = self.players.build_of(effect.source_entity_id);
                hits.retain(|hit| build.hitting(hit.target_id).meets_all(&modifier.conditions));

                procs.extend(hits.into_iter().map(|hit| {
                    let proc = Proc {
                        modifier: idx,
                        at: hit.at,
                        scale: hit.scale,
                        takes_back_cast: hit.takes_back_cast,
                    };
                    (*key, proc)
                }));
            }
        }

        for (key, proc) in procs {
            let Some(effect) = self.active_effects.get_mut(&key) else {
                continue;
            };
            let def = self.definitions.def(key.def);
            let is_over = effect.is_timer_expired() || effect.is_ready(def, proc.at);
            if effect.is_removed() || (is_over && effect.ends_at.is_some_and(|end| end < proc.at)) {
                continue;
            }
            effect.proc(key, def, &mut self.timing, &self.players, &proc);
        }
    }
}
