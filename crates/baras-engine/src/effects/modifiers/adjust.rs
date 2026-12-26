use baras_types::EffectModifier;

use crate::dsl::seconds::delta;
use crate::effects::players::Players;
use crate::effects::timing::Timing;
use crate::effects::{ActiveEffect, EffectDefinition, EffectKey};
use crate::game_time::GameTime;

/// A modifier whose trigger was hit
pub(super) struct Proc {
    /// In the definition's `modifiers`
    pub modifier: usize,
    pub at: GameTime,
    /// Multiplies the duration adjustment (`ResourceSpent` per amount, `per_stack`)
    pub scale: f32,
    /// The cast was cut short, so its cooldown never began
    pub takes_back_cast: bool,
}

impl ActiveEffect {
    /// False while the modifier's lockout runs
    pub(super) fn proc(
        &mut self,
        key: EffectKey,
        def: &EffectDefinition,
        timing: &mut Timing,
        players: &Players,
        proc: &Proc,
    ) -> bool {
        if !timing.may_modify(key, def, proc.modifier, self.applied_at, proc.at) {
            return false;
        }
        let modifier = &def.modifiers[proc.modifier];
        self.recharge(def, timing, players, proc.at);
        if modifier.cancel && proc.takes_back_cast {
            self.take_back_cast();
        } else if modifier.cancel {
            self.reset(def, proc.at);
        } else {
            self.adjust(def, modifier, timing, players, proc);
        }
        true
    }

    /// A refill goes to the effective duration; capped at `max_duration_secs` from application and never before the
    /// proc. An extension the log places after the proc revives a timer-expired effect.
    fn adjust(
        &mut self,
        def: &EffectDefinition,
        modifier: &EffectModifier,
        timing: &Timing,
        players: &Players,
        proc: &Proc,
    ) {
        let Some(expires) = self.expires_at else {
            return;
        };
        if self.has_charges() && !self.is_recharging() {
            return;
        }
        let adjust_secs = modifier.adjust_duration_secs * proc.scale;
        let new_expires = if modifier.refill_duration {
            let caster_id = self.source_entity_id;
            let Some(duration) = timing.duration(def, players, caster_id, proc.at, self.buff_secs) else {
                return;
            };
            proc.at + duration
        } else if adjust_secs != 0.0 {
            // Can fire on every hit of a log
            expires.checked_add(delta(adjust_secs)).unwrap_or(expires)
        } else {
            return;
        };
        let clamped = match modifier.max_duration_secs {
            Some(max) => {
                let cap = self.applied_at + delta(max);
                self.max_expires_at.get_or_insert(cap);
                new_expires.min(cap)
            }
            None => new_expires,
        };
        // Seconds that are left over shorten neither the ready state nor the next recharge
        let earliest = (proc.at + delta(def.cooldown_ready_secs)).min(expires).max(proc.at);
        let final_expires = clamped.max(earliest);
        self.expires_at = Some(final_expires);
        // `duration` (the fill denominator) stays at the base: fill_percent clamps to 1.0, so an extension shows a
        // full bar until remaining drops back below it. Inflating it shrank the bar on every proc.

        if modifier.refill_duration || adjust_secs > 0.0 {
            self.cue = Default::default();
            self.on_end_alert_fired = false;
        }
        self.is_refreshed |= modifier.refill_duration;
        if final_expires > proc.at {
            self.revive();
        }
        self.recharge(def, timing, players, proc.at);
    }
}
