use tracing;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use chrono::NaiveDateTime;

use crate::cue::{CueQueue, CueSource, FiredAlert};
use crate::dsl::LoadedBoss;
use crate::dsl::seconds;
use crate::game_data::{Difficulty, Discipline, Role};
use crate::signal::GameSignal;
use crate::timers::definition::{BossRef, LoadedTimer};

use super::active::secs_until;
use super::audio::cues::format_alert_text;
use super::reactive::{Forecast, ReactiveTracker};
use super::run::FightRun;
use super::signals::handlers as signal_handlers;
use super::signals::matching::any_branch;
use super::{ActiveTimer, TimerKey, TimerPreferences, TimerTrigger, TriggerContext};
use crate::encounter::matching::trigger_eval::FilterContext;
use crate::encounter::mechanics::{TimerEvents, evaluate_conditions};

use crate::dsl::{TriggerExt, TriggerKind};

/// What the timers are for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimerMode {
    Live,
    /// Every role's timers, no spoken numbers (one locks a dynamic bar), and which bars the boss model removed
    Replay,
    /// Only the timers that phases, counters and shields read
    ForPhases,
}

#[derive(Debug)]
pub struct TimerManager {
    pub(super) mode: TimerMode,
    pub(super) definitions: HashMap<String, Arc<LoadedTimer>>,

    /// Each kind maps to the definitions whose trigger (or nested `AnyOf`) can produce it, so a signal scans only
    /// those.
    trigger_index: HashMap<TriggerKind, Vec<Arc<LoadedTimer>>>,
    preferences: TimerPreferences,

    pub(super) run: FightRun,
    pub(super) cues: CueQueue,

    /// `expired` is cleared by `expire`, the rest per signal, so chain triggers within a signal see only
    /// that signal's events.
    pub(super) signal_events: TimerEvents,

    /// The same across a whole `handle_signals` or `tick_at` call, for the timer feedback loop
    batch_events: TimerEvents,

    /// Timers the boss model removed (it can no longer come), kept until taken; only in a replay
    model_removals: Vec<String>,

    /// Counts on from fight to fight: a UI tells blocks apart by it
    pub(super) last_block: u8,
    pub(super) countdown_turn: super::audio::countdown_turn::CountdownTurn,

    /// Read when a bar starts
    pub(super) display: baras_types::TimerDisplay,

    /// None when no loaded timer has `wait_for_ability`
    pub(super) reactive: Option<ReactiveTracker>,
    board: Option<super::BossBoard>,
    /// The Boss Priority overlay is open: board NPCs' models load and run (never in the parse worker)
    board_enabled: bool,
    /// The signal is a cast the model will not see (an NPC missing from it, or out of combat): a refreshable
    /// model-driven bar restarts on it like a fixed timer
    cast_unmodelled: bool,

    pub(super) local_player_id: Option<i64>,
    current_role: Option<Role>,
}

impl Default for TimerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TimerManager {
    /// None while its overlay is closed or nothing is modeled
    pub fn boss_board(&self) -> Option<&super::BossBoard> {
        self.board.as_ref()
    }

    /// Takes effect on the next definitions load, which loads the board NPCs' models
    pub(crate) fn set_board_enabled(&mut self, enabled: bool) {
        self.board_enabled = enabled;
        if !enabled {
            self.board = None;
        }
    }

    pub(crate) fn take_model_removals(&mut self) -> Vec<String> {
        std::mem::take(&mut self.model_removals)
    }

    pub fn new() -> Self {
        Self::with_mode(TimerMode::Live)
    }

    pub(crate) fn with_mode(mode: TimerMode) -> Self {
        Self {
            mode,
            definitions: HashMap::new(),
            trigger_index: HashMap::new(),
            preferences: TimerPreferences::new(),
            run: FightRun::default(),
            cues: CueQueue::new(CueSource::Timer),
            signal_events: TimerEvents::default(),
            batch_events: TimerEvents::default(),
            model_removals: Vec::new(),
            last_block: 0,
            countdown_turn: Default::default(),
            // raw until the app sets the user's choice (tests and tools build managers directly)
            display: baras_types::TimerDisplay {
                smooth_model_bars: false,
                ..Default::default()
            },
            reactive: None,
            board: None,
            board_enabled: false,
            cast_unmodelled: false,
            local_player_id: None,
            current_role: None,
        }
    }

    pub fn set_preferences(&mut self, preferences: TimerPreferences) {
        self.preferences = preferences;
    }

    /// Bars already running keep the mode they started with
    pub fn set_display(&mut self, display: baras_types::TimerDisplay) {
        self.display = display;
    }

    fn model_on(&self) -> bool {
        self.reactive.is_some()
    }

    pub fn preferences(&self) -> &TimerPreferences {
        &self.preferences
    }

    /// In place of the ones loaded before. Bars that run stay as they started
    pub fn load_boss_definitions(&mut self, bosses: &[LoadedBoss]) {
        self.definitions.clear();

        let mut duplicate_count = 0;
        let mut wanted: hashbrown::HashSet<i64> = hashbrown::HashSet::new();
        let mut model_paths: Vec<&Path> = Vec::new();

        for boss in bosses {
            if !boss.enabled {
                tracing::debug!(boss_id = %boss.id, "Skipping disabled boss definition");
                continue;
            }
            // the model also feeds the boss priority board while its overlay is open
            if self.board_enabled
                && let Some(path) = boss.model_path.as_deref()
                && !model_paths.contains(&path)
            {
                model_paths.push(path);
            }
            let boss_ref = Arc::new(BossRef::of(boss));
            let phase_relevant = (self.mode == TimerMode::ForPhases).then(|| boss.phase_relevant_timer_ids());
            let conflicts = boss.dynamic_timer_conflicts();
            for timer in &boss.timers {
                if !timer.enabled || phase_relevant.as_ref().is_some_and(|ids| !ids.contains(&timer.id)) {
                    continue;
                }
                let mut def = timer.clone();
                // A custom overlay can link state to a bundled dynamic timer after the file check
                if !def.wait_for_ability.is_empty() {
                    if conflicts.contains(&def.id.as_str()) {
                        tracing::warn!(timer_id = %def.id, "wait_for_ability ignored: timer drives encounter state");
                        def.wait_for_ability.clear();
                    } else if let Some(path) = boss.model_path.as_deref() {
                        wanted.extend(def.wait_for_ability.iter().map(|&a| a as i64));
                        if !model_paths.contains(&path) {
                            model_paths.push(path);
                        }
                    }
                }

                if let Some(existing) = self.definitions.get(&def.id) {
                    tracing::warn!(
                        timer_id = %def.id,
                        first_name = %existing.name,
                        first_boss = %existing.boss.name,
                        duplicate_name = %def.name,
                        duplicate_boss = %boss.name,
                        "Duplicate timer ID, keeping first"
                    );
                    duplicate_count += 1;
                    continue;
                }

                let loaded = LoadedTimer::new(def, Arc::clone(&boss_ref));
                self.definitions.insert(loaded.id.clone(), Arc::new(loaded));
            }
        }

        // Boss models are read only when a loaded timer asks for one or the board is open
        let mut models = super::reactive::AreaModels::new();
        for path in model_paths {
            match super::reactive::load_area_models(path) {
                Ok(area) => models.extend(area),
                Err(err) => tracing::warn!(path = %path.display(), %err, "Boss model not loaded, timers stay static"),
            }
        }
        self.reactive = ReactiveTracker::new(models, wanted, self.board_enabled);

        tracing::info!(
            timer_count = self.definitions.len(),
            boss_count = bosses.len(),
            duplicates_skipped = duplicate_count,
            "Loaded the timers of the area's bosses"
        );

        self.validate_timer_chains();

        self.rebuild_trigger_index();

        // Mid-combat loads need nothing special: handle_combat_time_triggers runs every tick and backdates start
        // timestamps.
    }

    pub fn set_local_player_id(&mut self, entity_id: i64) {
        self.local_player_id = Some(entity_id);
    }

    pub fn set_player_context(&mut self, player_id: i64, discipline_id: i64) {
        self.local_player_id = Some(player_id);
        self.current_role = Discipline::from_guid(discipline_id).map(|d| d.role());
    }

    fn validate_timer_chains(&self) {
        let mut broken_chains = Vec::new();

        for (id, def) in &self.definitions {
            if let Some(ref chain_to) = def.chains_to
                && !self.definitions.contains_key(chain_to)
            {
                broken_chains.push((id.clone(), chain_to.clone()));
            }
        }

        if !broken_chains.is_empty() {
            tracing::warn!(count = broken_chains.len(), "Broken timer chain references found");
            for (timer_id, missing_ref) in &broken_chains {
                tracing::warn!(
                    timer_id = %timer_id,
                    chains_to = %missing_ref,
                    "Timer chains to non-existent target"
                );
            }
        }
    }

    fn rebuild_trigger_index(&mut self) {
        self.trigger_index.clear();
        let mut kinds_buf = Vec::new();
        let mut seen = HashSet::new();
        for def in self.definitions.values() {
            kinds_buf.clear();
            seen.clear();
            def.trigger.collect_kinds(&mut kinds_buf);
            for &kind in &kinds_buf {
                // One log line is both the hit dealt and the hit taken
                let kind = match kind {
                    TriggerKind::DamageDealt => TriggerKind::DamageTaken,
                    kind => kind,
                };
                if seen.insert(kind) {
                    self.trigger_index.entry(kind).or_default().push(Arc::clone(def));
                }
            }
        }
    }

    pub(super) fn definitions_for_kind(&self, kind: TriggerKind) -> &[Arc<LoadedTimer>] {
        static EMPTY: &[Arc<LoadedTimer>] = &[];
        self.trigger_index.get(&kind).map_or(EMPTY, |v| v.as_slice())
    }

    pub(super) fn active_definitions(
        &self,
        kind: TriggerKind,
        encounter: &crate::encounter::CombatEncounter,
        now: NaiveDateTime,
        matches: impl Fn(&TimerTrigger) -> bool,
    ) -> Vec<Arc<LoadedTimer>> {
        self.definitions_for_kind(kind)
            .iter()
            .filter(|d| any_branch(&d.trigger, &matches) && self.is_definition_active(d, encounter, now))
            .cloned()
            .collect()
    }

    pub(super) fn filter_context<'a>(&self, encounter: &'a crate::encounter::CombatEncounter) -> FilterContext<'a> {
        FilterContext::of(encounter, self.local_player_id)
    }

    /// `known` is the time of the last log line: what the boss model knows. Shown bars hold and end on it, never on
    /// `now`, which runs ahead of lines the game writes late (replay and live agree)
    pub fn tick_at(&mut self, now: NaiveDateTime, known: NaiveDateTime, encounter: &crate::encounter::CombatEncounter) {
        self.signal_events.clear();
        self.batch_events.clear();
        // No signal of this fight yet: its first one clears whatever would start here
        if self.run.encounter_id.is_none() {
            return;
        }

        // So combat-time triggers fire even when no events arrive
        signal_handlers::handle_combat_time_triggers(self, encounter, now);

        self.process_expirations(now, now, known, encounter);

        self.process_countdown_alerts(now);

        self.follow_chains(now, now, encounter);

        self.batch_events.drain_from(&mut self.signal_events);

        self.cue_running_bars(now, encounter);
    }

    /// When the next fixed timer runs out. Dynamic ones end with their shown bar and nothing depends on them
    pub(crate) fn next_end(&self) -> Option<NaiveDateTime> {
        self.run
            .active_timers
            .values()
            .filter(|t| !t.model && !t.is_dropped())
            .map(|t| t.expires_at)
            .min()
    }

    /// A moment between two lines or ticks: what ends or starts at `at` carries that time
    pub(crate) fn run_out(
        &mut self,
        at: NaiveDateTime,
        now: NaiveDateTime,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        self.signal_events.clear();
        self.batch_events.clear();
        if self.run.encounter_id.is_none() {
            return;
        }
        signal_handlers::handle_combat_time_triggers(self, encounter, now);
        self.expire(at, now, false, encounter);
        self.follow_chains(at, now, encounter);
        self.batch_events.drain_from(&mut self.signal_events);
    }

    pub fn active_timers(&self) -> Vec<&ActiveTimer> {
        self.run.active_timers.values().collect()
    }

    /// For `CombatEncounter.timer_remaining` conditions. Per-target timers report their max remaining instance.
    pub fn timer_remaining_snapshot_at(&self, now: NaiveDateTime) -> hashbrown::HashMap<String, f32> {
        let mut snapshot = hashbrown::HashMap::new();
        for timer in self.run.active_timers.values().filter(|t| !t.is_dropped()) {
            let remaining = timer.remaining_secs(now);
            if remaining > 0.0 {
                let entry = snapshot.entry(timer.id().to_string()).or_insert(0.0f32);
                if remaining > *entry {
                    *entry = remaining;
                }
            }
        }
        snapshot
    }

    /// For the timer feedback loop
    pub fn take_batch_events(&mut self) -> TimerEvents {
        std::mem::take(&mut self.batch_events)
    }

    /// `TimerTimeRemaining` conditions get a fresh snapshot from `active_timers`, not the encounter's one cached
    /// before signal dispatch.
    pub(super) fn is_definition_active(
        &self,
        def: &LoadedTimer,
        encounter: &crate::encounter::CombatEncounter,
        now: NaiveDateTime,
    ) -> bool {
        if !def.runs_in(encounter) || !self.preferences.is_enabled(def) {
            return false;
        }
        let fresh = def
            .conditions
            .iter()
            .any(|c| c.uses_timer_time_remaining())
            .then(|| self.timer_remaining_snapshot_at(now));
        let timers_left = fresh.as_ref().unwrap_or(&encounter.mechanics.timer_remaining);
        evaluate_conditions(encounter, &def.conditions, timers_left)
    }

    pub(super) fn start_timer(
        &mut self,
        def: &Arc<LoadedTimer>,
        timestamp: NaiveDateTime,
        target_id: Option<i64>,
        trigger_context: Option<TriggerContext>,
        now: NaiveDateTime,
    ) {
        let key = TimerKey::new(&def.id, target_id);
        if let Some(lockout) = def.retrigger_lockout_secs {
            if let Some(&last) = self.run.last_fired.get(&key)
                && ((timestamp - last).num_milliseconds() as f32) < lockout * 1000.0
            {
                return;
            }
            self.run.last_fired.insert(key.clone(), timestamp);
        }

        // A mover never shows a bar: it moves the end of the listed running timers, keeping their fill
        if !def.moves_timer.is_empty() {
            let end = timestamp + seconds::delta(def.duration_secs);
            for timer in self.run.active_timers.values_mut() {
                if def.moves_timer.iter().any(|id| id == timer.id()) {
                    timer.move_end(end, timestamp);
                }
            }
            return;
        }

        let look = self.preferences.look(def);
        let role_hidden = self.mode != TimerMode::Replay && !self.preferences.is_role_visible(def, self.current_role);

        let should_alert_on_start =
            !role_hidden && (def.is_alert || matches!(look.alert_on, baras_types::AlertTrigger::OnApply));

        if should_alert_on_start {
            let raw_text = look.alert_text.as_deref().unwrap_or(&look.name);
            let text = format_alert_text(raw_text, trigger_context.as_ref());
            // Only instant alerts carry audio here; regular timers play audio via offset/countdown/expiry, AlertOn
            // only controls the text alert.
            let (alert_audio_enabled, alert_audio_file) = if def.is_alert {
                (look.audio_enabled, look.audio_file.clone())
            } else {
                (false, None)
            };
            self.cues.push(FiredAlert {
                id: def.id.clone(),
                name: look.name.clone(),
                text,
                color: Some(look.color),
                timestamp,
                alert_text_enabled: true,
                audio_enabled: alert_audio_enabled,
                audio_file: alert_audio_file,
                icon_ability_id: look.icon_ability_id,
                remaining_secs: None,
            });
        }

        if def.is_alert {
            self.signal_events.started.push(def.id.clone());
            self.cancel_timers_matching(now, |t| t.matches_timer_started(&def.id));
            return;
        }

        // a dropped ability's X restarts fresh
        match self.run.active_timers.get(&key).map(|t| t.is_dropped()) {
            Some(true) => {
                self.run.active_timers.remove(&key);
            }
            Some(false) => {
                // One that follows the boss model keeps counting: the forecast moves its zero, and only the awaited
                // cast restarts it (unless the model never sees this cast)
                if def.can_be_refreshed && (def.wait_for_ability.is_empty() || !self.model_on() || self.cast_unmodelled)
                {
                    let existing = self.run.active_timers.get_mut(&key).unwrap();
                    existing.refresh(timestamp);
                    self.cancel_timers_matching(now, |t| t.matches_timer_started(&def.id));
                }
                return;
            }
            None => {}
        }

        let mut timer = ActiveTimer::start(
            Arc::clone(def),
            look,
            target_id,
            timestamp,
            trigger_context,
            role_hidden,
        );
        if self.model_on() && !def.wait_for_ability.is_empty() {
            timer.apply_display(&self.display, def.window_gcds);
            timer.forecast_pending = true;
            timer.model = true;
        } else if let Some(gcds) = def.window_gcds {
            timer.fixed_window = seconds::delta(gcds.max(0.0) * baras_types::BOSS_GCD_SECS);
        }
        self.run.active_timers.insert(key, timer);

        self.signal_events.started.push(def.id.clone());

        self.cancel_timers_matching(now, |t| t.matches_timer_started(&def.id));
    }

    /// Chains are followed as the vec grows; each timer ID is processed once per signal so circular definitions
    /// terminate. Returns the processed length, to resume from.
    fn start_timers_on_start(
        &mut self,
        from: usize,
        at: NaiveDateTime,
        now: NaiveDateTime,
        encounter: &crate::encounter::CombatEncounter,
    ) -> usize {
        let mut i = from;
        while i < self.signal_events.started.len() {
            let started_id = self.signal_events.started[i].clone();
            i += 1;
            if self.signal_events.started[..i - 1].contains(&started_id) {
                continue;
            }
            let matching: Vec<_> = self.active_definitions(TriggerKind::TimerStarted, encounter, at, |t| {
                t.matches_timer_started(&started_id)
            });

            for def in matching {
                self.start_timer(&def, at, None, None, now);
            }
        }
        i
    }

    /// Timers that start on another starting, then those that start or cancel on one being canceled, and what those
    /// start
    fn follow_chains(&mut self, at: NaiveDateTime, now: NaiveDateTime, encounter: &crate::encounter::CombatEncounter) {
        let started_done = self.start_timers_on_start(0, at, now, encounter);
        for timer_id in self.signal_events.canceled.clone() {
            self.start_timers_on_cancel(&timer_id, at, now, encounter);
            self.cancel_timers_matching(now, |t| t.matches_timer_canceled(&timer_id));
        }
        self.start_timers_on_start(started_done, at, now, encounter);
    }

    pub(super) fn start_event_timer(
        &mut self,
        def: &Arc<LoadedTimer>,
        timestamp: NaiveDateTime,
        source_id: i64,
        target_id: i64,
        mut ctx: Option<TriggerContext>,
        now: NaiveDateTime,
    ) {
        let instance_id = if def.per_source {
            if let Some(ctx) = &mut ctx {
                ctx.caster_number = Some(self.caster_number(ctx.source_name, source_id));
            }
            Some(source_id)
        } else {
            def.per_target.then_some(target_id)
        };
        self.start_timer(def, timestamp, instance_id, ctx, now);
    }

    /// 1-based, among same-named casters
    fn caster_number(&mut self, name: crate::intern::IStr, id: i64) -> usize {
        if !self.run.casters.contains(&(name, id)) {
            self.run.casters.push((name, id));
        }
        let same_name = self.run.casters.iter().filter(|(n, _)| *n == name);
        same_name.take_while(|(_, other)| *other != id).count() + 1
    }

    pub(super) fn cancel_caster_timers(&mut self, caster_id: i64, now: NaiveDateTime) {
        let keys: Vec<_> = self
            .run
            .active_timers
            .keys()
            .filter(|key| {
                key.instance_id == Some(caster_id)
                    && self.definitions.get(&key.definition_id).is_some_and(|d| d.per_source)
            })
            .cloned()
            .collect();
        for key in keys {
            self.cancel_active(key, now);
        }
    }

    /// A canceled bar stays dimmed with an X for one GCD (silent, blocks nothing), then leaves. Bars with
    /// `show_cancelled` off go at once; one already showing its X is not canceled again
    fn cancel_active(&mut self, key: TimerKey, now: NaiveDateTime) {
        let show_x = self.display.show_cancelled;
        match self.run.active_timers.get_mut(&key) {
            None => return,
            Some(timer) if timer.is_dropped() => return,
            Some(timer) if show_x => timer.drop_at(now),
            Some(_) => {
                self.run.active_timers.remove(&key);
            }
        }
        self.signal_events.canceled.push(key.definition_id);
    }

    pub(super) fn cancel_timers_matching<F>(&mut self, now: NaiveDateTime, trigger_matches: F)
    where
        F: Fn(&TimerTrigger) -> bool,
    {
        let keys_to_cancel: Vec<_> = self
            .run
            .active_timers
            .iter()
            .filter_map(|(key, timer)| {
                if let Some(def) = self.definitions.get(timer.id())
                    && let Some(ref cancel_trigger) = def.cancel_trigger
                    && any_branch(cancel_trigger, &trigger_matches)
                {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect();

        for key in keys_to_cancel {
            self.cancel_active(key, now);
        }
    }

    fn process_expirations(
        &mut self,
        at: NaiveDateTime,
        now: NaiveDateTime,
        known: NaiveDateTime,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        // shown bars follow the forecast (a hold running out); a dropped one leaves after its X
        self.run.active_timers.retain(|_, t| !t.drop_done(now));
        for timer in self.run.active_timers.values_mut().filter(|t| !t.is_dropped()) {
            timer.follow_forecast(known.min(now));
        }
        self.latch_blocks(now);
        self.sync_block_cues(now);
        self.cue_shown_bars(now);
        self.expire(at, now, true, encounter);
    }

    /// Fixed timers that ended by `at`, which is also when they repeat and what they start begins. Dynamic ones end by
    /// `now`, what the player sees
    fn expire(
        &mut self,
        at: NaiveDateTime,
        now: NaiveDateTime,
        with_dynamic: bool,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        self.signal_events.expired.clear();
        let expired_keys: Vec<_> = self
            .run
            .active_timers
            .iter()
            .filter(|(_, timer)| match timer.model {
                true => with_dynamic && timer.has_expired(now),
                false => timer.has_expired(at),
            })
            .map(|(key, _)| key.clone())
            .collect();

        let mut chains_to_start: Vec<(String, Option<i64>)> = Vec::new();

        for key in expired_keys {
            if let Some(timer) = self.run.active_timers.get_mut(&key)
                && timer.can_repeat()
            {
                timer.repeat(if timer.model { now } else { at });
                self.signal_events.expired.push(key.definition_id);
                continue;
            }

            if let Some(timer) = self.run.active_timers.remove(&key) {
                self.signal_events.expired.push(key.definition_id);
                // already cued at its shown zero (a model-driven bar held as "~0")
                let cued = timer.shown_expiry_fired;
                // a raw bar in a block reached its zero uncast: the block plays its sound now, the bar is gone before
                // `block_sounds` would see it
                let block_sound = timer.block != 0
                    && !cued
                    && !timer.role_hidden
                    && self.take_block_sound(timer.block, timer.look.audio_enabled, now);
                let should_fire_audio = block_sound
                    || (!cued
                        && !timer.role_hidden
                        && timer.look.audio_enabled
                        && timer.look.audio_offset == 0
                        && timer.block == 0);
                let should_fire_expire_alert = !cued && !timer.role_hidden && timer.alerts_on_expire();

                if should_fire_audio || should_fire_expire_alert {
                    self.cues.push(FiredAlert {
                        alert_text_enabled: should_fire_expire_alert,
                        audio_enabled: should_fire_audio,
                        audio_file: if block_sound {
                            Some(self.display.block_sound.clone())
                        } else {
                            timer.look.audio_file.clone()
                        },
                        ..timer.alert(timer.alert_line(), now)
                    });
                }
                if let Some(next_timer_id) = timer.def.chains_to.clone() {
                    chains_to_start.push((next_timer_id, timer.instance_id));
                }
            }
        }

        for (next_timer_id, target_id) in chains_to_start {
            if let Some(next_def) = self.definitions.get(&next_timer_id).cloned()
                && self.is_definition_active(&next_def, encounter, at)
            {
                self.start_timer(&next_def, at, target_id, None, now);
            }
        }

        let expired_ids = self.signal_events.expired.clone();
        for expired_id in &expired_ids {
            let matching: Vec<_> = self.active_definitions(TriggerKind::TimerExpires, encounter, at, |t| {
                t.matches_timer_expires(expired_id)
            });

            for def in matching {
                self.start_timer(&def, at, None, None, now);
            }
        }

        for expired_id in &expired_ids {
            self.cancel_timers_matching(now, |t| t.matches_timer_expires(expired_id));
        }
    }

    /// None out of combat (the model sees nothing then)
    fn model_combat_start(&self, encounter: &crate::encounter::CombatEncounter) -> Option<NaiveDateTime> {
        encounter
            .lifecycle
            .enter_combat_time
            .filter(|_| encounter.lifecycle.state == crate::encounter::EncounterState::InCombat)
    }

    /// Runs before expirations, so a timer whose ability was just cast completes through the normal expiry path.
    fn apply_forecasts(
        &mut self,
        signal: &GameSignal,
        encounter: &crate::encounter::CombatEncounter,
        clock_now: NaiveDateTime,
    ) {
        if self.reactive.is_none() {
            return;
        }
        let combat_start = self.model_combat_start(encounter);
        let difficulty = encounter.ident.difficulty;
        let master = matches!(
            difficulty,
            Some(Difficulty::Master4 | Difficulty::Master8 | Difficulty::Master16)
        );
        let Some(reactive) = &mut self.reactive else { return };
        reactive.set_difficulty(difficulty);
        // a changed model moves every bar; otherwise only bars started since the last forecast
        let changed = reactive.observe(signal, combat_start, master);
        // no board on story: nothing there needs it
        let story = matches!(difficulty, Some(Difficulty::Story8 | Difficulty::Story16));
        if changed && self.board_enabled && !story {
            let mut board = reactive
                .board(signal.timestamp())
                .map(|(start, board)| super::reactive::label_board(start, board, &self.definitions));
            if let Some(board) = board.as_mut() {
                let now = (signal.timestamp() - board.start).num_milliseconds() as f64 / 1000.0;
                board.keep_next(self.board.as_ref(), now);
            }
            self.board = board;
        }
        if !changed && !self.run.active_timers.values().any(|t| t.forecast_pending) {
            return;
        }
        let now = signal.timestamp();
        let display = &self.display;
        let mut canceled = Vec::new();
        // blocks a bar was cast from: the pool's next turn cues again
        let mut cast_blocks = Vec::new();
        // bars cast just before their shown zero: (the zero's alert, its block, its own sound owed)
        let mut early_zeros = Vec::new();
        for (key, timer) in &mut self.run.active_timers {
            let Some(def) = self.definitions.get(timer.id()) else {
                continue;
            };
            let pending = std::mem::take(&mut timer.forecast_pending);
            if def.wait_for_ability.is_empty() || timer.is_dropped() || !(changed || pending) {
                continue;
            }
            // the awaited cast happened: a refreshable timer starts over, any other is at zero now
            let awaited = timer.started_at != now && reactive.was_just_cast(&def.wait_for_ability);
            if awaited && timer.block != 0 {
                cast_blocks.push(timer.block);
            }
            // a cast landing within a GCD before the shown zero is that zero: its cue plays now, since the restart
            // below would swallow it
            if awaited
                && timer.shown.is_some()
                && !timer.shown_expiry_fired
                && !timer.role_hidden
                && secs_until(timer.shown_end(), now) <= baras_types::BOSS_GCD_SECS
            {
                timer.shown_expiry_fired = true;
                let own_audio = timer.zero_plays_audio();
                let alert = FiredAlert {
                    alert_text_enabled: timer.alerts_on_expire(),
                    audio_file: timer.look.audio_file.clone(),
                    ..timer.alert(timer.alert_line(), now)
                };
                early_zeros.push((alert, timer.block, own_audio, timer.look.audio_enabled));
            }
            if awaited && def.can_be_refreshed {
                timer.refresh(now);
                timer.apply_display(display, def.window_gcds);
            }
            if awaited && !def.can_be_refreshed {
                timer.end_at_cast(now);
                continue;
            }
            timer.tie_slot = None;
            let (end, tie_slot) = match reactive.forecast(&def.wait_for_ability, now) {
                Forecast::Unknown => continue,
                // only a change in the model removes a bar: a first forecast may predate its phase
                Forecast::NotPossible if !changed => continue,
                Forecast::NotPossible => {
                    canceled.push(key.clone());
                    continue;
                }
                Forecast::At(time) => (time.max(now), None),
                Forecast::Shared(time, _) => (time.max(now), Some(time)),
                // a near tie never pulls an opted-in running bar earlier (Overcharge after Revan's Force Bond)
                Forecast::Tied(time) if def.hold_on_near_tie && timer.started_at != now && time < timer.expires_at => {
                    continue;
                }
                Forecast::Tied(time) => (time.max(now), None),
            };
            timer.tie_slot = tie_slot;
            if end != timer.expires_at {
                timer.move_end(end, now);
            }
        }
        for (mut alert, block, own_audio, bar_audio) in early_zeros {
            // a bar in a block is silent: its block plays the sound. The cast bar has left the block by now, so its
            // own audio setting still counts for the block
            if block == 0 {
                alert.audio_enabled = own_audio;
            } else if self.take_block_sound(block, bar_audio, now) {
                alert.audio_enabled = true;
                alert.audio_file = Some(self.display.block_sound.clone());
            }
            if alert.audio_enabled || alert.alert_text_enabled {
                self.cues.push(alert);
            }
        }
        self.group_ties();
        self.latch_blocks(now);
        for id in cast_blocks {
            self.rearm_block(id);
        }
        self.sync_block_cues(now);
        for key in canceled {
            if self.mode == TimerMode::Replay {
                self.model_removals.push(key.definition_id.clone());
            }
            self.cancel_active(key, clock_now);
        }
    }

    pub(crate) fn start_timers_on_cancel(
        &mut self,
        canceled_timer_id: &str,
        at: NaiveDateTime,
        now: NaiveDateTime,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        let keys_to_start: Vec<_> = self.active_definitions(TriggerKind::TimerCanceled, encounter, at, |t| {
            t.matches_timer_canceled(canceled_timer_id)
        });

        for key in keys_to_start {
            self.start_timer(&key, at, None, None, now);
        }
    }

    /// `now` and `known` as for `tick_at`. The timer feedback loop sees every event of the batch
    pub fn handle_signals(
        &mut self,
        signals: &[GameSignal],
        encounter: &crate::encounter::CombatEncounter,
        now: NaiveDateTime,
        known: NaiveDateTime,
    ) {
        self.batch_events.clear();
        for signal in signals {
            self.on_signal(signal, encounter, now, known);
            self.batch_events.drain_from(&mut self.signal_events);
        }
        self.cue_running_bars(now, encounter);
    }

    pub(super) fn on_signal(
        &mut self,
        signal: &GameSignal,
        encounter: &crate::encounter::CombatEncounter,
        now: NaiveDateTime,
        known: NaiveDateTime,
    ) {
        self.cast_unmodelled = match signal {
            GameSignal::AbilityActivated { source_npc_id, .. } => {
                self.model_combat_start(encounter).is_none()
                    || !self.reactive.as_ref().is_some_and(|r| r.tracks(*source_npc_id))
            }
            _ => false,
        };
        // ─── Context-setting signals: always process (bypass recency filter) ───
        // Context-setting signals bypass the definitions check: boss/combat context must be set before definitions
        // load, or a load/combat-start race breaks timers.
        match signal {
            GameSignal::PlayerInitialized { entity_id, .. } => {
                self.local_player_id = Some(*entity_id);
                return;
            }
            GameSignal::DisciplineChanged {
                entity_id,
                discipline_id,
                ..
            } => {
                if self.local_player_id == Some(*entity_id) {
                    self.current_role = Discipline::from_guid(*discipline_id).map(|d| d.role());
                }
                return;
            }
            GameSignal::AreaEntered { .. } => return,
            GameSignal::CombatEnded { .. } => {
                self.end_run();
                return;
            }

            _ => {}
        }

        if self.definitions.is_empty() {
            return;
        }

        // ─── Encounter change detection ────────────────────────────────────────
        if self.run.encounter_id != Some(encounter.id) {
            self.end_run();
            self.run.encounter_id = Some(encounter.id);
            self.board = None;
        }

        // Batch-level accumulation happens in handle_signals() after each call
        self.signal_events.started.clear();
        self.signal_events.canceled.clear();

        signal_handlers::handle(self, encounter, signal, now);

        signal_handlers::handle_combat_time_triggers(self, encounter, now);

        self.apply_forecasts(signal, encounter, now);

        // Live, `now` can be past the line: what ends in between waits for its turn
        let at = signal.timestamp();
        self.process_expirations(at, now, known, encounter);

        self.follow_chains(at, now, encounter);
    }
}
