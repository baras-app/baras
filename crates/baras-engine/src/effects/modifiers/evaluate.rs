use super::adjust::Proc;
use super::matching;
use crate::effects::{EffectKey, EffectTracker};
use crate::signal::Signal;

impl EffectTracker {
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
                if !self
                    .players
                    .build_of(effect.source_entity_id)
                    .meets_all(&modifier.conditions)
                {
                    continue;
                }
                let mut hits: Vec<matching::Hit> = Vec::new();
                matching::collect_hits(
                    trigger,
                    modifier.requires_crit,
                    matching::Holders {
                        caster: effect.source_entity_id,
                        holder: effect.target_entity_id,
                    },
                    signals,
                    &charge_snapshots,
                    &mut hits,
                );

                procs.extend(hits.into_iter().map(|hit| {
                    let proc = Proc {
                        modifier: idx,
                        at: hit.at,
                        scale: hit.scale,
                    };
                    (*key, proc)
                }));
            }
        }

        for (key, proc) in procs {
            let Some(effect) = self.active_effects.get_mut(&key) else {
                continue;
            };
            if effect.is_removed() || (effect.is_timer_expired() && effect.expires_at.is_some_and(|e| e < proc.at)) {
                continue;
            }
            effect.proc(
                key,
                self.definitions.def(key.def),
                &mut self.timing,
                &self.players,
                &proc,
            );
        }
    }
}
