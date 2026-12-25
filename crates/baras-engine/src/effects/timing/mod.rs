mod alacrity;

use std::time::Duration;

use crate::dsl::seconds;
use crate::effects::EffectDefinition;
use crate::game_time::GameTime;

use alacrity::AlacrityBuffTracker;

/// What turns a definition's seconds into real ones
#[derive(Debug, Default)]
pub(in crate::effects) struct Timing {
    pub(in crate::effects) alacrity_percent: f32,
    pub(in crate::effects) buffs: AlacrityBuffTracker,
    /// Milliseconds, may be negative; corrects a consistent discrepancy in alacrity-scaled durations
    pub(in crate::effects) latency_ms: i16,
}

impl Timing {
    fn total_alacrity(&self, at: GameTime) -> f32 {
        self.alacrity_percent + self.buffs.bonus_percent(at)
    }

    pub(in crate::effects) fn icd(&self, modifier: &baras_types::EffectModifier, at: GameTime) -> Option<f32> {
        let icd = modifier.icd_secs?;
        let alacrity = if modifier.icd_affected_by_alacrity {
            self.total_alacrity(at)
        } else {
            0.0
        };
        Some(if alacrity > 0.0 {
            icd / (1.0 + alacrity / 100.0)
        } else {
            icd
        })
    }

    /// (base_duration / (1 + alacrity)) + bias + cooldown_ready_secs. `at` is the triggering event's log
    /// time; temporary alacrity buffs are evaluated against it, never `now`.
    pub(in crate::effects) fn duration(&self, def: &EffectDefinition, at: GameTime) -> Option<Duration> {
        def.duration_secs.map(|base_secs| {
            let total_alacrity = self.total_alacrity(at);
            let adjusted = if def.is_affected_by_alacrity && total_alacrity > 0.0 {
                base_secs / (1.0 + total_alacrity / 100.0)
            } else {
                base_secs
            };
            let with_bias = if def.is_affected_by_alacrity && self.latency_ms != 0 {
                adjusted + (self.latency_ms as f32 / 1000.0)
            } else {
                adjusted
            };
            let total = with_bias + def.cooldown_ready_secs;
            seconds::duration(total)
        })
    }
}
