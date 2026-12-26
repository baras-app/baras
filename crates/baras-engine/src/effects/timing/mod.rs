mod alacrity;
mod lockouts;

use std::time::Duration;

use crate::dsl::seconds;
use crate::effects::players::Players;
use crate::effects::{EffectDefinition, EffectKey};
use crate::game_time::GameTime;

use alacrity::AlacrityBuffTracker;
use lockouts::{Lockouts, Part};

/// What turns a definition's seconds into real ones
#[derive(Debug, Default)]
pub(in crate::effects) struct Timing {
    pub(in crate::effects) alacrity_percent: f32,
    pub(in crate::effects) buffs: AlacrityBuffTracker,
    /// Milliseconds, may be negative; corrects a consistent discrepancy in alacrity-scaled durations
    pub(in crate::effects) latency_ms: i16,
    pub(in crate::effects) lockouts: Lockouts,
}

impl Timing {
    fn total_alacrity(&self, at: GameTime) -> f32 {
        self.alacrity_percent + self.buffs.bonus_percent(at)
    }

    /// Begins the start's lockout. False while one runs
    pub(in crate::effects) fn try_start(&mut self, key: EffectKey, def: &EffectDefinition, at: GameTime) -> bool {
        self.lockouts
            .fire((key, Part::Start), def.retrigger_lockout_secs, None, at)
    }

    /// Begins the lockout of this alert, the effect's `nth`. False while one runs
    pub(in crate::effects) fn try_alert(
        &mut self,
        key: EffectKey,
        nth: usize,
        alert: &baras_types::EffectAlert,
        at: GameTime,
    ) -> bool {
        self.lockouts
            .fire((key, Part::Alert(nth)), alert.retrigger_lockout_secs, None, at)
    }

    /// Begins the lockout of this modifier. False while one runs
    pub(in crate::effects) fn try_modify(
        &mut self,
        key: EffectKey,
        def: &EffectDefinition,
        modifier: usize,
        applied_at: GameTime,
        at: GameTime,
    ) -> bool {
        let settings = &def.modifiers[modifier];
        let since = settings.icd_from_application.then_some(applied_at);
        let secs = self.modifier_lockout(settings, at);
        self.lockouts.fire((key, Part::Modifier(modifier)), secs, since, at)
    }

    fn modifier_lockout(&self, modifier: &baras_types::EffectModifier, at: GameTime) -> Option<f32> {
        let secs = modifier.retrigger_lockout_secs?;
        let alacrity = if modifier.icd_affected_by_alacrity {
            self.total_alacrity(at)
        } else {
            0.0
        };
        Some(if alacrity > 0.0 {
            secs / (1.0 + alacrity / 100.0)
        } else {
            secs
        })
    }

    /// ((base_duration + modifiers without a trigger) / (1 + alacrity)) + bias + cooldown_ready_secs. `at` is the
    /// triggering event's log time; temporary alacrity buffs are evaluated against it, never `now`. `buff_secs` are
    /// `ActiveEffect::buff_secs`.
    pub(in crate::effects) fn duration(
        &self,
        def: &EffectDefinition,
        players: &Players,
        caster_id: i64,
        at: GameTime,
        buff_secs: f32,
    ) -> Option<Duration> {
        def.duration_secs.map(|secs| {
            let base_secs = if def.is_duration_from_player {
                secs
            } else {
                (players.build_of(caster_id).length_secs(secs, &def.modifiers) + buff_secs).max(0.0)
            };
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
