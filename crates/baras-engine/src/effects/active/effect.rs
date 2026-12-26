//! The game's `RemoveEffect` is authoritative; the duration timer is only a
//! fallback for removals the log never writes.

use std::time::Duration;

use crate::game_time::GameTime;

use super::{Lifecycle, LogNames};
use crate::effects::EffectDefinition;
use crate::effects::alerts::CountdownCue;
use crate::game_data::on_side;
use crate::name::Name;
use crate::signal::EntityRef;

#[derive(Debug, Clone)]
pub struct ActiveEffect {
    pub game_effect_id: u64,
    /// The caster's side
    pub(in crate::effects) is_republic: bool,
    pub display_text: String,
    /// Kept only when it contains `{stack}`, to re-resolve on stack change
    display_template: Option<String>,

    // ─── Entities ───────────────────────────────────────────────────────────
    pub source_entity_id: i64,
    pub source_name: Name,
    pub target_entity_id: i64,
    pub target_name: Name,
    /// Set when a cast is held by its caster: the id behind `target_name`
    pub(in crate::effects) cast_target_id: Option<i64>,
    pub ability_name: Name,
    pub effect_name: Name,

    // ─── Timing (game time) ─────────────────────────────────────────────────
    pub applied_at: GameTime,
    /// None = indefinite
    pub expires_at: Option<GameTime>,
    pub last_refreshed_at: GameTime,
    pub duration: Option<Duration>,
    pub lifecycle: Lifecycle,
    /// With several charges those left, see `recharge.rs`
    pub stacks: u8,
    /// As of the last use
    pub max_charges: u8,

    // ─── Alerts ─────────────────────────────────────────────────────────────
    /// By alert, as far as a countdown needed one
    pub(in crate::effects) cue: Vec<CountdownCue>,
    pub on_end_alert_fired: bool,
    /// The game removed it
    pub(in crate::effects) removed_at: Option<GameTime>,
    /// A modifier ended it
    pub(in crate::effects) was_reset: bool,
    /// Since the last sweep, as is the next one
    pub(in crate::effects) is_refreshed: bool,
    pub(in crate::effects) stacks_seen: u8,
    /// Picked up late: the first count the log gives is no change
    pub(in crate::effects) is_stack_count_assumed: bool,
    /// Since the last sweep
    pub(in crate::effects) charge_back_at: Option<GameTime>,

    // ─── Modifier state ─────────────────────────────────────────────────────
    /// What running game effects added to its length at the start. A refresh keeps it: they may be gone by then
    pub(in crate::effects) buff_secs: f32,
    /// Cap set by refill modifiers with `max_duration_secs`, shown as "elapsed / max"
    pub max_expires_at: Option<GameTime>,
}

impl ActiveEffect {
    /// `game_effect_id` is the icon fallback; `duration` is alacrity-scaled.
    pub(in crate::effects) fn from_definition(
        def: &EffectDefinition,
        game_effect_id: u64,
        is_republic: bool,
        (source_entity_id, target_entity_id): (i64, i64),
        names: LogNames,
        event_timestamp: GameTime,
        duration: Option<Duration>,
    ) -> Self {
        let expires_at = duration.map(|d| event_timestamp + chrono::Duration::milliseconds(d.as_millis() as i64));
        let mut effect = Self {
            game_effect_id,
            is_republic,
            display_text: String::new(),
            display_template: None,
            source_entity_id,
            source_name: names.source,
            target_entity_id,
            target_name: names.target,
            cast_target_id: None,
            ability_name: names.ability,
            effect_name: names.effect,
            applied_at: event_timestamp,
            expires_at,
            last_refreshed_at: event_timestamp,
            duration,
            lifecycle: Lifecycle::Live,
            stacks: 1,
            max_charges: 1,
            cue: Vec::new(),
            on_end_alert_fired: false,
            removed_at: None,
            was_reset: false,
            is_refreshed: false,
            stacks_seen: 0,
            is_stack_count_assumed: false,
            charge_back_at: None,
            buff_secs: 0.0,
            max_expires_at: None,
        };
        effect.set_display_template(def);
        effect
    }

    pub(crate) fn refresh(&mut self, event_timestamp: GameTime, duration: Option<Duration>) {
        self.last_refreshed_at = event_timestamp;

        if let Some(d) = duration {
            self.expires_at = Some(event_timestamp + chrono::Duration::milliseconds(d.as_millis() as i64));
            self.duration = Some(d);
        }
        self.runs_again();
    }

    /// Leaves `last_refreshed_at` alone so the stale-removal window that guards
    /// DoT reapplication is unaffected (ModifyCharges with `is_refreshed_on_modify`).
    pub(crate) fn refresh_duration(&mut self, event_timestamp: GameTime, duration: Duration) {
        self.expires_at = Some(event_timestamp + chrono::Duration::milliseconds(duration.as_millis() as i64));
        self.duration = Some(duration);
        self.runs_again();
    }

    fn runs_again(&mut self) {
        self.lifecycle = Lifecycle::Live;
        self.on_end_alert_fired = false;
        self.cue.clear();
        self.removed_at = None;
        self.was_reset = false;
        self.is_refreshed = true;
    }

    /// The refresh was a new start: it had ended, or was in its ready state
    pub(in crate::effects) fn starts_anew(&mut self) {
        self.is_refreshed = false;
        self.stacks_seen = 0;
    }

    /// One instance per caster: the newest target holds it
    pub(in crate::effects) fn move_to(&mut self, holder: EntityRef, def: &EffectDefinition) {
        if (self.target_entity_id, self.target_name) != (holder.id, holder.name) {
            self.target_entity_id = holder.id;
            self.target_name = holder.name;
            self.set_display_template(def);
        }
    }

    /// From the log, which never knows the charges of an ability
    pub(crate) fn set_stacks(&mut self, stacks: u8) {
        if !self.has_charges() {
            self.set_count(stacks);
        }
    }

    pub(in crate::effects) fn set_count(&mut self, stacks: u8) {
        if self.stacks != stacks
            && let Some(template) = &self.display_template
        {
            self.display_text = self.log_names().format(template, stacks);
        }
        self.stacks = stacks;
        if std::mem::take(&mut self.is_stack_count_assumed) {
            self.stacks_seen = stacks;
        }
    }

    pub fn stack_in_text(&self) -> bool {
        self.display_template.is_some()
    }

    pub(crate) fn set_display_template(&mut self, def: &EffectDefinition) {
        let template = def.display_text_for(self.is_republic);
        self.display_text = self.log_names().format(template, self.stacks);
        self.display_template = template.contains("{stack}").then(|| template.to_string());
    }

    pub(in crate::effects) fn log_names(&self) -> LogNames {
        LogNames {
            source: self.source_name,
            target: self.target_name,
            ability: self.ability_name,
            effect: self.effect_name,
        }
    }

    pub(crate) fn mark_removed(&mut self) {
        if !self.is_removed() {
            self.lifecycle = Lifecycle::Removed;
        }
    }

    pub(crate) fn mark_timer_expired(&mut self) {
        if self.lifecycle == Lifecycle::Live {
            self.lifecycle = Lifecycle::TimerExpired;
        }
    }

    pub(crate) fn revive(&mut self) {
        if self.lifecycle == Lifecycle::TimerExpired {
            self.lifecycle = Lifecycle::Live;
        }
    }

    /// Housekeeping removal (combat end, zone change, death): the game didn't
    /// end the effect, so no end alert or sound fires.
    pub(crate) fn discard(&mut self) {
        if self.is_removed() {
            return;
        }
        self.lifecycle = Lifecycle::Discarded {
            alert_fired: self.on_end_alert_fired,
        };
        self.on_end_alert_fired = true;
        self.charge_back_at = None;
    }

    /// Game `RemoveEffect`. Re-arms the end alert of an effect discarded earlier
    /// in the same batch, e.g. a death handled just before the removal line.
    pub(crate) fn confirm_removed(&mut self, at: GameTime) {
        if let Lifecycle::Discarded { alert_fired } = self.lifecycle {
            self.on_end_alert_fired = alert_fired;
        }
        self.lifecycle = Lifecycle::Removed;
        self.removed_at = Some(at);
    }

    pub fn is_removed(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Removed | Lifecycle::Discarded { .. })
    }

    pub fn is_timer_expired(&self) -> bool {
        self.lifecycle == Lifecycle::TimerExpired
    }

    /// Compared by name since cast-triggered effects are held on the caster.
    pub fn is_on_someone_else(&self) -> bool {
        self.target_name != self.source_name
    }

    pub(in crate::effects) fn icon_ability_id(&self, def: &EffectDefinition) -> u64 {
        (def.icon_ability_id).map_or(self.game_effect_id, |id| on_side(id, self.is_republic))
    }

    pub fn is_displayed(&self) -> bool {
        self.lifecycle == Lifecycle::Live
    }

    pub(crate) fn has_duration_expired(&self, current_game_time: GameTime) -> bool {
        self.expires_at
            .map(|expires| current_game_time >= expires)
            .unwrap_or(false)
    }

    pub fn is_active(&self, current_game_time: GameTime) -> bool {
        !self.is_removed() && !self.has_duration_expired(current_game_time)
    }

    /// As the player sees it: one removed and applied again at once never stopped
    pub(in crate::effects) fn is_running(&self, def: &EffectDefinition, now: GameTime) -> bool {
        !matches!(self.lifecycle, Lifecycle::Discarded { .. } | Lifecycle::TimerExpired)
            && self.remaining_base_secs(def, now).is_none_or(|left| left > 0.0)
    }

    /// For `ignore_refreshes`: a trigger during the ready state is a fresh
    /// activation, not a refresh.
    pub(in crate::effects) fn is_in_base_duration(&self, def: &EffectDefinition, now: GameTime) -> bool {
        self.is_active(now) && self.remaining_base_secs(def, now).is_some_and(|left| left > 0.0)
    }

    pub fn remaining_secs(&self, current_game_time: GameTime) -> Option<f32> {
        self.expires_at.map(|expires| {
            let remaining = expires - current_game_time;
            (remaining.num_milliseconds().max(0) as f32) / 1000.0
        })
    }

    /// Excludes the ready state. In game time, never the system clock, which drifts from SWTOR's
    pub(in crate::effects) fn remaining_base_secs(&self, def: &EffectDefinition, now: GameTime) -> Option<f32> {
        (self.remaining_secs(now)).map(|left| (left - def.cooldown_ready_secs).max(0.0))
    }
}
