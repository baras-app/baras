use baras_types::EffectModifier;

use crate::dsl::seconds::delta;
use crate::effects::timing::Timing;
use crate::effects::{ActiveEffect, EffectDefinition};
use crate::game_time::GameTime;

/// A modifier whose trigger was hit
pub(super) struct Proc {
    /// In the definition's `modifiers`
    pub modifier: usize,
    pub at: GameTime,
    /// Multiplies the duration adjustment (`ResourceSpent` per amount)
    pub scale: f32,
}

impl ActiveEffect {
    /// False while the modifier's own cooldown runs
    pub(super) fn proc(&mut self, def: &EffectDefinition, timing: &Timing, proc: &Proc) -> bool {
        let modifier = &def.modifiers[proc.modifier];
        self.ensure_modifier_icd(def.modifiers.len());
        let icd = timing.icd(modifier, proc.at);
        if !self.modifier_icd_ready(proc.modifier, icd, modifier.icd_from_application, proc.at) {
            return false;
        }
        self.modifier_last_proc[proc.modifier] = Some(proc.at);
        if modifier.cancel {
            self.mark_removed();
        } else {
            self.adjust(def, modifier, timing, proc);
        }
        true
    }

    /// A refill goes to the effective duration; capped at `max_duration_secs` from application and never before the
    /// proc. An extension the log places after the proc revives a timer-expired effect.
    fn adjust(&mut self, def: &EffectDefinition, modifier: &EffectModifier, timing: &Timing, proc: &Proc) {
        let Some(expires) = self.expires_at else {
            return;
        };
        let adjust_secs = modifier.adjust_duration_secs * proc.scale;
        let new_expires = if modifier.refill_duration {
            let Some(duration) = timing.duration(def, proc.at) else {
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
        let final_expires = clamped.max(proc.at);
        self.expires_at = Some(final_expires);
        // `duration` (the fill denominator) stays at the base: fill_percent clamps to 1.0, so an extension shows a
        // full bar until remaining drops back below it. Inflating it shrank the bar on every proc.

        if modifier.refill_duration || adjust_secs > 0.0 {
            self.cue = Default::default();
            self.on_end_alert_fired = false;
        }
        if final_expires > proc.at {
            self.revive();
        }
    }
}
