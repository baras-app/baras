//! The game's `RemoveEffect` is authoritative; the duration timer is only a
//! fallback for removals the log never writes.

use std::time::Duration;

use chrono::NaiveDateTime;

use super::log_names::LogNames;
use super::{DefId, DisplayTarget, EffectDefinition, Lifecycle};
use crate::context::{CueState, IStr};
use baras_types::RefreshScope;

#[derive(Debug, Clone)]
pub struct ActiveEffect {
    pub definition_id: String,
    pub game_effect_id: u64,
    pub name: String,
    pub display_text: String,
    /// Kept only when it contains `{stack}`, to re-resolve on stack change
    display_template: Option<String>,

    // ─── Entities ───────────────────────────────────────────────────────────
    pub source_entity_id: i64,
    pub source_name: IStr,
    pub target_entity_id: i64,
    pub target_name: IStr,
    /// Set when a cast is held by its caster: the id behind `target_name`
    pub(super) cast_target_id: Option<i64>,
    pub ability_name: IStr,
    pub effect_name: IStr,

    // ─── Timing (game time) ─────────────────────────────────────────────────
    pub applied_at: NaiveDateTime,
    /// None = indefinite
    pub expires_at: Option<NaiveDateTime>,
    pub last_refreshed_at: NaiveDateTime,
    pub duration: Option<Duration>,
    pub lifecycle: Lifecycle,
    pub stacks: u8,

    // ─── Display (cached from definition) ───────────────────────────────────
    pub color: [u8; 4],
    pub display_targets: Vec<DisplayTarget>,
    pub icon_ability_id: u64,
    /// 0 = always show
    pub show_at_secs: f32,
    pub show_icon: bool,
    pub display_source: bool,
    pub show_target: bool,
    pub cooldown_ready_secs: f32,

    // ─── Audio ──────────────────────────────────────────────────────────────
    pub cue: CueState,
    pub countdown_start: u8,
    pub countdown_voice: String,
    pub audio_file: Option<String>,
    /// Seconds before expiry
    pub audio_offset: u8,
    pub audio_enabled: bool,
    pub on_end_alert_fired: bool,

    // ─── Modifier state ─────────────────────────────────────────────────────
    /// Cap set by refill modifiers with `max_duration_secs`, shown as "elapsed / max"
    pub max_expires_at: Option<NaiveDateTime>,
    /// Parallel to the definition's `modifiers`, for `icd_secs`; sized lazily
    pub modifier_last_proc: Vec<Option<NaiveDateTime>>,
}

impl ActiveEffect {
    /// `game_effect_id` is the icon fallback; `duration` is alacrity-scaled.
    pub(super) fn from_definition(
        def: &EffectDefinition,
        game_effect_id: u64,
        (source_entity_id, target_entity_id): (i64, i64),
        names: LogNames,
        event_timestamp: NaiveDateTime,
        duration: Option<Duration>,
    ) -> Self {
        let expires_at = duration.map(|d| event_timestamp + chrono::Duration::milliseconds(d.as_millis() as i64));
        let mut effect = Self {
            definition_id: def.id.clone(),
            game_effect_id,
            name: String::new(),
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
            color: [0; 4],
            display_targets: Vec::new(),
            icon_ability_id: 0,
            show_at_secs: 0.0,
            show_icon: false,
            display_source: false,
            show_target: false,
            cooldown_ready_secs: 0.0,
            cue: CueState::default(),
            countdown_start: 0,
            countdown_voice: String::new(),
            audio_file: None,
            audio_offset: 0,
            audio_enabled: false,
            on_end_alert_fired: false,
            max_expires_at: None,
            modifier_last_proc: Vec::new(),
        };
        effect.apply_definition(def);
        effect
    }

    /// The only place cached settings are set: creation and definition reload
    pub fn apply_definition(&mut self, def: &EffectDefinition) {
        self.name = def.name.clone();
        self.set_display_template(def.display_text());
        self.color = def.effective_color();
        self.display_targets = def.display_targets.clone();
        self.icon_ability_id = def.icon_ability_id.unwrap_or(self.game_effect_id);
        self.show_at_secs = def.show_at_secs;
        self.show_icon = def.show_icon;
        self.display_source = def.display_source;
        self.show_target = def.show_target;
        self.cooldown_ready_secs = def.cooldown_ready_secs;
        self.countdown_start = def.audio.countdown_start;
        self.countdown_voice = def.audio.countdown_voice.clone().unwrap_or_else(|| "Amy".to_string());
        self.audio_file = def.audio.file.clone();
        self.audio_offset = def.audio.offset;
        self.audio_enabled = def.audio.enabled;
    }

    pub(crate) fn ensure_modifier_icd(&mut self, modifier_count: usize) {
        if self.modifier_last_proc.len() != modifier_count {
            self.modifier_last_proc.resize(modifier_count, None);
        }
    }

    /// With `from_application`, the initial application counts as a proc.
    pub(crate) fn modifier_icd_ready(
        &self,
        mod_idx: usize,
        icd: Option<f32>,
        from_application: bool,
        now: NaiveDateTime,
    ) -> bool {
        let Some(icd) = icd else { return true };
        let last = self.modifier_last_proc[mod_idx].or(if from_application { Some(self.applied_at) } else { None });
        match last {
            Some(last) => (now - last).num_milliseconds() as f32 / 1000.0 >= icd,
            None => true,
        }
    }

    pub(crate) fn refresh(&mut self, event_timestamp: NaiveDateTime, duration: Option<Duration>) {
        self.last_refreshed_at = event_timestamp;

        if let Some(d) = duration {
            self.expires_at = Some(event_timestamp + chrono::Duration::milliseconds(d.as_millis() as i64));
            self.duration = Some(d);
        }

        self.lifecycle = Lifecycle::Live;
        self.on_end_alert_fired = false;
        self.cue = CueState::default();
    }

    /// Leaves `last_refreshed_at` alone so the stale-removal window that guards
    /// DoT reapplication is unaffected (ModifyCharges with `is_refreshed_on_modify`).
    pub(crate) fn refresh_duration(&mut self, event_timestamp: NaiveDateTime, duration: Duration) {
        self.expires_at = Some(event_timestamp + chrono::Duration::milliseconds(duration.as_millis() as i64));
        self.duration = Some(duration);

        self.lifecycle = Lifecycle::Live;
        self.on_end_alert_fired = false;
        self.cue = CueState::default();
    }

    pub(crate) fn set_stacks(&mut self, stacks: u8) {
        if self.stacks != stacks
            && let Some(template) = &self.display_template
        {
            self.display_text = self.log_names().format(template, stacks);
        }
        self.stacks = stacks;
    }

    pub fn stack_in_text(&self) -> bool {
        self.display_template.is_some()
    }

    pub(crate) fn set_display_template(&mut self, template: &str) {
        self.display_text = self.log_names().format(template, self.stacks);
        self.display_template = template.contains("{stack}").then(|| template.to_string());
    }

    pub(super) fn log_names(&self) -> LogNames {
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
            audio_played: self.cue.sound_fired,
        };
        self.on_end_alert_fired = true;
        self.cue.sound_fired = true;
    }

    /// Game `RemoveEffect`. Re-arms the end alert of an effect discarded earlier
    /// in the same batch, e.g. a death handled just before the removal line.
    pub(crate) fn confirm_removed(&mut self) {
        if let Lifecycle::Discarded {
            alert_fired,
            audio_played,
        } = self.lifecycle
        {
            self.on_end_alert_fired = alert_fired;
            self.cue.sound_fired = audio_played;
        }
        self.lifecycle = Lifecycle::Removed;
    }

    pub fn is_removed(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Removed | Lifecycle::Discarded { .. })
    }

    pub fn is_timer_expired(&self) -> bool {
        self.lifecycle == Lifecycle::TimerExpired
    }

    /// Compared by name since cast-triggered effects are held on the caster.
    pub fn shows_target(&self) -> bool {
        self.show_target && self.target_name != self.source_name
    }

    pub fn is_displayed(&self) -> bool {
        self.lifecycle == Lifecycle::Live
    }

    pub(crate) fn has_duration_expired(&self, current_game_time: NaiveDateTime) -> bool {
        self.expires_at
            .map(|expires| current_game_time >= expires)
            .unwrap_or(false)
    }

    pub fn is_active(&self, current_game_time: NaiveDateTime) -> bool {
        !self.is_removed() && !self.has_duration_expired(current_game_time)
    }

    /// For `ignore_refreshes`: a trigger during the ready state is a fresh
    /// activation, not a refresh.
    pub(crate) fn is_in_base_duration(&self, current_game_time: NaiveDateTime) -> bool {
        if !self.is_active(current_game_time) {
            return false;
        }
        let remaining_total = self.remaining_secs(current_game_time).unwrap_or(0.0);
        !self.has_base_duration_ended(remaining_total)
    }

    pub fn remaining_secs(&self, current_game_time: NaiveDateTime) -> Option<f32> {
        self.expires_at.map(|expires| {
            let remaining = expires.signed_duration_since(current_game_time);
            (remaining.num_milliseconds().max(0) as f32) / 1000.0
        })
    }

    // ─── Audio/Display ──────────────────────────────────────────────────────
    // `remaining_total` comes from the tracker's interpolated game time, never
    // the system clock, which drifts from SWTOR's.

    /// Excludes the ready state
    pub fn remaining_base_secs(&self, remaining_total: f32) -> f32 {
        (remaining_total - self.cooldown_ready_secs).max(0.0)
    }

    pub(crate) fn has_base_duration_ended(&self, remaining_total: f32) -> bool {
        self.remaining_base_secs(remaining_total) <= 0.0
    }

    /// `show_at_secs` counts base time: 30 with 20 ready secs shows at 50 total.
    pub fn is_visible(&self, remaining_total: f32) -> bool {
        if self.show_at_secs <= 0.0 {
            return true;
        }
        let effective_threshold = self.show_at_secs + self.cooldown_ready_secs;
        remaining_total <= effective_threshold
    }
}

/// Source is part of the key so two healers' Kolto Shells on one target don't
/// collide. `None` drops an axis for `RefreshScope`; not 0, since target 0 is
/// a real log value (AoE / no target).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub def: DefId,
    pub source_entity_id: Option<i64>,
    pub target_entity_id: Option<i64>,
}

impl EffectKey {
    /// Used for both storage and lookup so they always agree.
    pub(crate) fn for_scope(def: DefId, scope: RefreshScope, source_entity_id: i64, target_entity_id: i64) -> Self {
        let (s, t) = match scope {
            RefreshScope::Both => (Some(source_entity_id), Some(target_entity_id)),
            RefreshScope::Source => (Some(source_entity_id), None),
            RefreshScope::Target => (None, Some(target_entity_id)),
        };
        Self {
            def,
            source_entity_id: s,
            target_entity_id: t,
        }
    }
}
