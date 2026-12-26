//! Abilities with several charges. The log never says how many are left, so they are counted: `stacks` are the charges
//! left, and `expires_at` ends the one recharge that runs

use std::time::Duration;

use crate::dsl::seconds::delta;
use crate::effects::players::Players;
use crate::effects::timing::Timing;
use crate::effects::{ActiveEffect, EffectDefinition};
use crate::game_time::GameTime;

impl ActiveEffect {
    pub(in crate::effects) fn has_charges(&self) -> bool {
        self.max_charges > 1
    }

    /// A charge is missing. Always false with a single one
    pub(in crate::effects) fn is_recharging(&self) -> bool {
        self.has_charges() && self.stacks < self.max_charges
    }

    /// The first use after all charges were back
    pub(in crate::effects) fn spend_first(&mut self, max_charges: u8) {
        self.max_charges = max_charges;
        self.stacks_seen = max_charges;
        self.set_count(max_charges.saturating_sub(1));
    }

    /// A use of an ability with several charges, once `recharge` ran up to `at`
    pub(in crate::effects) fn spend_charge(
        &mut self,
        def: &EffectDefinition,
        max_charges: u8,
        at: GameTime,
        duration: Duration,
        buff_secs: f32,
    ) {
        let missing = match self.is_in_base_duration(def, at) {
            false => 0,
            true if self.has_charges() => self.max_charges.saturating_sub(self.stacks),
            true => 1,
        };
        // With none left by our count the bar was too long: the charge used now is the one that was on its way
        if missing == 0 || missing >= max_charges {
            self.refresh_duration(at, duration);
            self.buff_secs = buff_secs;
        }
        if missing == 0 {
            self.spend_first(max_charges);
        } else {
            self.max_charges = max_charges;
            self.set_count(max_charges.saturating_sub(missing.saturating_add(1)));
        }
        self.last_refreshed_at = at;
        self.is_refreshed = false;
        self.charge_back_at = None;
    }

    /// Charges that are back by `now`. The next recharge begins when one ends
    pub(in crate::effects) fn recharge(
        &mut self,
        def: &EffectDefinition,
        timing: &Timing,
        players: &Players,
        now: GameTime,
    ) {
        while self.is_recharging() && !self.is_removed() {
            let end = self.expires_at.map(|at| at - delta(def.cooldown_ready_secs));
            let Some(end) = end.filter(|end| *end <= now) else {
                return;
            };
            self.set_count(self.stacks + 1);
            self.charge_back_at = Some(end);
            if !self.is_recharging() {
                return;
            }
            let caster_id = self.source_entity_id;
            self.buff_secs = players.build_of(caster_id).buff_secs(&def.modifiers);
            let Some(duration) = timing.duration(def, players, caster_id, end, self.buff_secs) else {
                return;
            };
            let is_refreshed = self.is_refreshed;
            self.refresh_duration(end, duration);
            self.is_refreshed = is_refreshed;
        }
    }

    /// The game gives back one charge and leaves the recharge that runs alone. Over once all are back
    pub(in crate::effects) fn reset(&mut self, def: &EffectDefinition, at: GameTime) {
        if self.is_recharging() {
            self.set_count(self.stacks + 1);
            self.charge_back_at = Some(at);
        }
        if self.is_recharging() {
            return;
        }
        let ready_until = at + delta(def.cooldown_ready_secs);
        match self.expires_at {
            Some(expires) if def.cooldown_ready_secs > 0.0 => self.expires_at = Some(expires.min(ready_until)),
            _ => {
                self.was_reset = true;
                self.mark_removed();
            }
        }
    }

    /// The cast was cut short, so its cooldown never began: silent, and a recharge that ran before it goes on
    pub(in crate::effects) fn take_back_cast(&mut self) {
        if self.is_recharging() {
            self.set_count(self.stacks + 1);
            self.stacks_seen = self.stacks;
        }
        if !self.is_recharging() {
            self.discard();
        }
    }
}
