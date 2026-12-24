use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono::NaiveDateTime;
use tracing;

use crate::combat_log::CombatEvent;
use crate::context::{GameClock, GameTime, parse_log_filename};
use crate::dsl::{AreaDefinitions, LoadedBoss};
use crate::effects::{DefinitionSet, EffectTracker};
use crate::encounter::mechanics::react_to_timer_events;
use crate::game_data::effect_type_id;
use crate::signal_processor::{EventProcessor, GameSignal, SignalHandler};
use crate::state::SessionCache;
use crate::storage::{EncounterWriter, EventMetadata, encounter_filename};
use crate::timers::TimerManager;

pub type DefinitionLoader = Box<dyn Fn(i64) -> Option<AreaDefinitions> + Send + Sync>;

/// Effect and timer tracking exist only in Live mode, to save memory in Historical.
pub struct ParsingSession {
    pub current_byte: Option<u64>,
    pub current_line: Option<u64>,
    pub active_file: Option<PathBuf>,
    pub game_session_date: Option<NaiveDateTime>,
    pub session_cache: Option<SessionCache>,
    processor: EventProcessor,
    signal_handlers: Vec<Box<dyn SignalHandler + Send + Sync>>,
    effect_tracker: Option<Arc<Mutex<EffectTracker>>>,
    timer_manager: Option<Arc<Mutex<TimerManager>>>,

    encounters_dir: Option<PathBuf>,
    encounter_idx: u32,
    encounter_writer: Option<EncounterWriter>,

    definition_loader: Option<Arc<DefinitionLoader>>,
    definitions_area_id: i64,
    area_resume: Option<Option<crate::history::AreaResume>>,
    /// Highest game time seen; never moves backward
    pub last_event_time: Option<NaiveDateTime>,

    pub last_event_instant: Option<std::time::Instant>,

    timer_clock: GameClock,
    /// Ahead of `timer_clock` by the age of a log opened late
    effect_clock: GameClock,
    /// Time of the latest log line
    known: Option<NaiveDateTime>,
}

impl ParsingSession {
    /// Last game timestamp advanced by monotonic wall time; stays in SWTOR's clock domain.
    pub fn interpolated_game_time(&self) -> Option<NaiveDateTime> {
        let game_time = self.last_event_time?;
        let received_at = self.last_event_instant?;
        let elapsed = received_at.elapsed();
        Some(game_time + chrono::Duration::milliseconds(elapsed.as_millis() as i64))
    }

    /// Anchor = max(event, interpolated now), so interpolated time never jumps back when a batch arrives.
    fn advance_game_time_anchor(&mut self, event_timestamp: NaiveDateTime) {
        let now = std::time::Instant::now();
        let anchor_time = match (self.last_event_time, self.last_event_instant) {
            (Some(gt), Some(inst)) => {
                let interp = gt + chrono::Duration::milliseconds(inst.elapsed().as_millis() as i64);
                if event_timestamp > interp {
                    event_timestamp
                } else {
                    interp
                }
            }
            _ => event_timestamp,
        };
        self.last_event_time = Some(anchor_time);
        self.last_event_instant = Some(now);
    }
}

impl Default for ParsingSession {
    fn default() -> Self {
        Self::live()
    }
}

impl ParsingSession {
    pub(crate) fn live() -> Self {
        Self {
            current_byte: None,
            current_line: None,
            active_file: None,
            game_session_date: None,
            session_cache: Some(SessionCache::new()),
            processor: EventProcessor::new(),
            signal_handlers: Vec::new(),
            effect_tracker: Some(Arc::new(Mutex::new(EffectTracker::default()))),
            timer_manager: Some(Arc::new(Mutex::new(TimerManager::default()))),
            encounters_dir: None,
            encounter_idx: 0,
            encounter_writer: None,
            definition_loader: None,
            definitions_area_id: 0,
            area_resume: None,
            last_event_time: None,
            last_event_instant: None,
            timer_clock: GameClock::default(),
            effect_clock: GameClock::default(),
            known: None,
        }
    }

    pub(crate) fn historical() -> Self {
        Self {
            current_byte: None,
            current_line: None,
            active_file: None,
            game_session_date: None,
            session_cache: Some(SessionCache::new()),
            processor: EventProcessor::new(),
            signal_handlers: Vec::new(),
            effect_tracker: None,
            timer_manager: None,
            encounters_dir: None,
            encounter_idx: 0,
            encounter_writer: None,
            definition_loader: None,
            definitions_area_id: 0,
            area_resume: None,
            last_event_time: None,
            last_event_instant: None,
            timer_clock: GameClock::on_event_time(),
            effect_clock: GameClock::on_event_time(),
            known: None,
        }
    }

    pub fn timer_replay(timer_manager: TimerManager) -> Self {
        Self {
            timer_manager: Some(Arc::new(Mutex::new(timer_manager))),
            ..Self::historical()
        }
    }

    pub(crate) fn tick_timers_at(&mut self, game_time: NaiveDateTime) {
        if let Some(cache) = &mut self.session_cache {
            let lifecycle = &mut cache.current_encounter_mut().lifecycle;
            if lifecycle.enter_combat_time.is_some() && lifecycle.state == crate::encounter::EncounterState::InCombat {
                lifecycle.update_combat_time(game_time);
            }
        }
        self.timer_clock.advance(game_time);
        self.tick_timers();
        self.process_timer_feedback_loop(game_time);
    }

    fn tick_timers(&self) {
        if let (Some(timer_mgr), Some(cache), Some(now)) =
            (&self.timer_manager, &self.session_cache, self.timer_clock.now())
        {
            timer_mgr.lock().unwrap_or_else(|p| p.into_inner()).tick_at(
                now,
                self.known.unwrap_or(now),
                cache.current_encounter(),
            );
        }
    }

    /// The timers' clock, for `TimerManager::bars`. `None` before the first line
    pub fn timers_now(&self) -> Option<GameTime> {
        self.timer_clock.now().map(GameTime::from_log)
    }

    /// The effects' clock, for `EffectTracker::views`. `None` before the first line
    pub fn effects_now(&self) -> Option<GameTime> {
        self.effect_clock.now().map(GameTime::from_log)
    }

    pub fn new(path: PathBuf, definitions: DefinitionSet) -> Self {
        let date_stamp = path
            .file_name()
            .and_then(|f| f.to_str())
            .and_then(parse_log_filename)
            .map(|(_, dt)| dt);

        Self {
            current_byte: None,
            current_line: None,
            active_file: Some(path),
            game_session_date: date_stamp,
            session_cache: Some(SessionCache::new()),
            processor: EventProcessor::new(),
            signal_handlers: Vec::new(),
            effect_tracker: Some(Arc::new(Mutex::new(EffectTracker::new(definitions)))),
            timer_manager: Some(Arc::new(Mutex::new(TimerManager::default()))),
            encounters_dir: None,
            encounter_idx: 0,
            encounter_writer: None,
            definition_loader: None,
            definitions_area_id: 0,
            area_resume: None,
            last_event_time: None,
            last_event_instant: None,
            timer_clock: GameClock::default(),
            effect_clock: GameClock::default(),
            known: None,
        }
    }

    pub fn set_definition_loader(&mut self, loader: Arc<DefinitionLoader>) {
        self.definition_loader = Some(loader);
    }

    pub fn load_area_definitions(&self, area_id: i64) -> Option<AreaDefinitions> {
        self.definition_loader.as_ref().and_then(|loader| loader(area_id))
    }

    pub fn area_bosses(&self, area_id: i64) -> Option<&[LoadedBoss]> {
        let cache = self.session_cache.as_ref()?;
        (area_id != 0 && self.definitions_area_id == area_id).then(|| cache.boss_definitions())
    }

    pub fn install_area_definitions(&mut self, area_id: i64, defs: AreaDefinitions, force: bool) {
        if let Some(timer_mgr) = &self.timer_manager
            && let Ok(mut timer_mgr) = timer_mgr.lock()
        {
            timer_mgr.load_boss_definitions(defs.bosses.clone());
        }
        if let Some(cache) = &mut self.session_cache {
            cache.install_area_definitions(area_id, defs, force);
        }
        self.definitions_area_id = area_id;
    }

    pub(crate) fn reload_area_definitions(&mut self, area_id: i64, force: bool) -> bool {
        let Some(defs) = self.load_area_definitions(area_id) else {
            return false;
        };
        self.install_area_definitions(area_id, defs, force);
        true
    }

    pub fn restore_area_definitions(&mut self) {
        let Some(area_id) = self.session_cache.as_ref().map(|c| c.current_area.area_id) else {
            return;
        };
        if area_id != 0
            && self.reload_area_definitions(area_id, false)
            && let Some(cache) = &mut self.session_cache
        {
            cache.restore_timer_start_fired();
        }
    }

    pub fn add_signal_handler(&mut self, handler: Box<dyn SignalHandler + Send + Sync>) {
        self.signal_handlers.push(handler);
    }

    /// Historical opens show encounter data only; all consumers handle a None tracker.
    pub fn disable_effect_tracking(&mut self) {
        self.effect_tracker = None;
    }

    pub fn area_resume_pending(&self) -> bool {
        !matches!(self.area_resume, Some(None))
    }

    /// Entry lines a crash/disconnect log never wrote, once it shows the player is still in the
    /// previous log's instance.
    fn resumed_entry_events(&mut self, event: &CombatEvent) -> Option<(String, [CombatEvent; 2])> {
        if matches!(self.area_resume, Some(None))
            || matches!(
                event.effect.type_id,
                effect_type_id::AREAENTERED | effect_type_id::DISCIPLINECHANGED
            )
        {
            return None;
        }
        if self.session_cache.as_ref().is_none_or(|c| c.current_area.area_id != 0) {
            self.area_resume = Some(None);
            return None;
        }
        let resume = self.area_resume.get_or_insert_with(|| {
            self.active_file
                .as_deref()
                .and_then(crate::history::AreaResume::for_log)
        });
        let resume = resume.as_mut()?;
        let found = resume
            .entry_events(event)?
            .ok()
            .map(|e| (resume.previous_log().to_owned(), e));
        self.area_resume = Some(None);
        if let Some((previous, _)) = &found {
            tracing::info!(
                previous,
                "Log started mid-session: resumed the previous log's area and player"
            );
        }
        found
    }

    pub fn process_event(&mut self, event: CombatEvent) {
        self.advance_game_time_anchor(event.timestamp);
        self.known = self.known.max(Some(event.timestamp));

        if let Some((previous, entry)) = self.resumed_entry_events(&event) {
            for replayed in entry {
                self.process_event(replayed);
            }
            if let Some(cache) = &mut self.session_cache {
                cache.missing_area = false;
                cache.resumed_from = Some(previous);
            }
        }

        // Install the new area's definitions BEFORE processing its entry, so
        // bosses and area rules apply from the next line on
        if event.effect.type_id == effect_type_id::AREAENTERED {
            let area_id = event.effect.effect_id;
            if area_id != 0
                && self
                    .session_cache
                    .as_ref()
                    .is_some_and(|c| c.current_area.area_id != area_id)
                && self.reload_area_definitions(area_id, false)
            {
                tracing::info!(area_id, "Sync loaded area definitions");
            }
        }

        // Tick first, on interpolated game time so OS/SWTOR clock skew can't cause false timeouts
        let interp_now = self.interpolated_game_time().unwrap_or(event.timestamp);
        let tick_signals = self
            .session_cache
            .as_mut()
            .map(|cache| crate::signal_processor::tick_combat_state(cache, interp_now))
            .unwrap_or_default();

        if !tick_signals.is_empty() {
            let should_flush_tick = tick_signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. }));
            self.dispatch_signals(&tick_signals);
            if should_flush_tick {
                self.flush_encounter_parquet();
            }
        }

        if let Some(cache) = &mut self.session_cache {
            let (signals, event, was_accumulated) = self.processor.process_event(event, cache);

            // After processing so metadata has the updated phase; only accumulated events (no pre-combat/grace)
            if was_accumulated && let Some(writer) = &mut self.encounter_writer {
                let mut metadata = EventMetadata::from_cache(cache, self.encounter_idx, &event);

                let credits = cache.shields.credits();
                if !credits.is_empty() {
                    metadata.shield_credits = Some(credits.to_vec());
                }

                writer.push_event(&event, &metadata);
            }

            let should_flush = signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. }));

            let event_timestamp = event.timestamp;

            // ── Timer feedback loop ─────────────────────────────────────────
            self.dispatch_signals(&signals);
            self.process_timer_feedback_loop(event_timestamp);

            if should_flush {
                self.flush_encounter_parquet();
            }
        }
    }

    fn flush_encounter_parquet(&mut self) {
        let Some(writer) = &mut self.encounter_writer else {
            return;
        };
        if writer.is_empty() {
            return;
        }

        let Some(dir) = &self.encounters_dir else {
            return;
        };

        let filename = encounter_filename(self.encounter_idx);
        let path = dir.join(&filename);

        if let Err(e) = writer.write_to_file(&path) {
            tracing::error!(
                encounter_idx = self.encounter_idx,
                error = %e,
                "Failed to write encounter parquet"
            );
        } else {
            tracing::info!(
                encounter_idx = self.encounter_idx,
                event_count = writer.len(),
                "Wrote encounter parquet"
            );
        }

        writer.clear();
        self.encounter_idx += 1;
    }

    pub fn enable_live_parquet(&mut self, encounters_dir: PathBuf, starting_idx: u32) {
        self.encounters_dir = Some(encounters_dir);
        self.encounter_idx = starting_idx;
        self.encounter_writer = Some(EncounterWriter::with_capacity(10_000));
    }

    fn dispatch_signals(&mut self, signals: &[GameSignal]) {
        // Update timer snapshot on encounter BEFORE dispatching signals,
        // so that timer_time_remaining conditions see current timer state.
        if let (Some(timer_mgr), Some(cache)) = (&self.timer_manager, &mut self.session_cache) {
            let timer_mgr = timer_mgr.lock().unwrap_or_else(|p| p.into_inner());
            let snapshot = self
                .timer_clock
                .now()
                .map(|now| timer_mgr.timer_remaining_snapshot_at(now))
                .unwrap_or_default();
            drop(timer_mgr);
            let enc = cache.current_encounter_mut();
            enc.mechanics.update_timer_snapshot(snapshot);
        }

        if let Some(known) = self.known
            && !signals.is_empty()
        {
            self.timer_clock.advance(known);
            self.effect_clock.advance(known);
        }

        let Some(cache) = &self.session_cache else {
            return;
        };

        let encounter = cache.current_encounter();
        let local_player_id = if cache.player_initialized {
            Some(cache.player.id)
        } else {
            None
        };

        for handler in &mut self.signal_handlers {
            handler.handle_signals(signals, encounter);
        }

        if let (Some(tracker), Some(now)) = (&self.effect_tracker, self.effect_clock.now()) {
            let mut tracker = tracker.lock().unwrap_or_else(|poisoned| {
                tracing::warn!("Effect tracker mutex was poisoned during signal dispatch, recovering");
                poisoned.into_inner()
            });
            tracker.handle_signals(signals, encounter, local_player_id, now);
        }

        if let (Some(timer_mgr), Some(now)) = (&self.timer_manager, self.timer_clock.now()) {
            let mut timer_mgr = timer_mgr.lock().unwrap_or_else(|poisoned| {
                tracing::warn!("Timer manager mutex was poisoned during signal dispatch, recovering");
                poisoned.into_inner()
            });
            // PlayerInitialized/DisciplineChanged are consumed by the parse worker on a mid-file open;
            // without this, LocalPlayer timers never match until the next area change.
            if let Some(pid) = local_player_id {
                timer_mgr.set_local_player_id(pid);
            }
            timer_mgr.handle_signals(signals, encounter, now, self.known.unwrap_or(now));
        }
    }

    fn process_timer_feedback_loop(&mut self, timestamp: chrono::NaiveDateTime) {
        const MAX_ITERATIONS: usize = 10;

        for iteration in 0..MAX_ITERATIONS {
            let events = {
                let Some(timer_mgr) = &self.timer_manager else {
                    return;
                };
                timer_mgr.lock().unwrap_or_else(|p| p.into_inner()).take_batch_events()
            };
            if events.is_empty() {
                break;
            }

            let Some(cache) = &mut self.session_cache else {
                return;
            };
            let new_signals = react_to_timer_events(cache, &events, timestamp);

            if new_signals.is_empty() {
                break;
            }

            self.dispatch_signals(&new_signals);

            if iteration == MAX_ITERATIONS - 1 {
                tracing::warn!(
                    "Timer feedback loop hit safety cap ({MAX_ITERATIONS} iterations). \
                     Possible circular timer/counter/phase definition."
                );
            }
        }
    }

    pub fn effect_tracker(&self) -> Option<Arc<Mutex<EffectTracker>>> {
        self.effect_tracker.as_ref().map(Arc::clone)
    }

    pub fn timer_manager(&self) -> Option<Arc<Mutex<TimerManager>>> {
        self.timer_manager.as_ref().map(Arc::clone)
    }

    pub(crate) fn tick(&mut self) {
        let tick_now = self
            .interpolated_game_time()
            .unwrap_or_else(|| chrono::Local::now().naive_local());
        if let Some(cache) = &mut self.session_cache {
            let signals = crate::signal_processor::tick_combat_state(cache, tick_now);
            if !signals.is_empty() {
                let should_flush = signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. }));

                self.dispatch_signals(&signals);

                if should_flush {
                    self.flush_encounter_parquet();
                }
            }
        }

        if let (Some(tracker), Some(now)) = (&self.effect_tracker, self.effect_clock.now()) {
            tracker.lock().unwrap_or_else(|p| p.into_inner()).tick_at(now);
        }

        if let Some(interp_time) = self.interpolated_game_time()
            && let Some(cache) = &mut self.session_cache
        {
            let lifecycle = &mut cache.current_encounter_mut().lifecycle;
            if lifecycle.enter_combat_time.is_some() && lifecycle.state == crate::encounter::EncounterState::InCombat {
                lifecycle.update_combat_time(interp_time);
            }
        }

        self.tick_timers();

        let feedback_time = self
            .interpolated_game_time()
            .or(self.last_event_time)
            .unwrap_or_else(|| chrono::Local::now().naive_local());
        self.process_timer_feedback_loop(feedback_time);
    }

    pub fn set_definitions(&self, definitions: DefinitionSet) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_definitions(definitions);
        }
    }

    pub fn set_timer_display(&self, display: baras_types::TimerDisplay) {
        if let Some(timers) = self.timer_manager() {
            timers.lock().unwrap_or_else(|p| p.into_inner()).set_display(display);
        }
    }

    pub fn set_boss_board(&self, enabled: bool) {
        if let Some(timers) = self.timer_manager() {
            timers
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .set_board_enabled(enabled);
        }
    }

    pub fn set_effect_alacrity(&self, alacrity_percent: f32) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_alacrity(alacrity_percent);
        }
    }

    pub fn set_effect_latency(&self, latency_ms: i16) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_latency(latency_ms);
        }
    }

    pub fn set_effects_opened_at(&mut self, last_line: NaiveDateTime, age: chrono::Duration) {
        self.effect_clock.advance(last_line + age);
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_opened_at(last_line, age);
        }
    }

    /// A log that stops mid-fight has no end event; ends the encounter at the last event so it reads as completed.
    pub fn finalize_open_encounter(&mut self) {
        let Some(exit_time) = self.last_event_time else {
            return;
        };
        let Some(ended) = self
            .session_cache
            .as_mut()
            .and_then(|c| crate::encounter::lifecycle::end_open_combat(c, exit_time))
        else {
            return;
        };

        self.dispatch_signals(&[ended]);
        self.flush_encounter_parquet();

        tracing::info!(%exit_time, "Finalized encounter left open at end of log");
    }

    pub fn encounters_dir(&self) -> Option<&std::path::PathBuf> {
        self.encounters_dir.as_ref()
    }

    pub fn encounter_writer(&self) -> Option<&crate::storage::EncounterWriter> {
        self.encounter_writer.as_ref()
    }

    pub fn summary(&self, encounter_id: u32) -> Option<&crate::EncounterSummary> {
        self.session_cache
            .as_ref()?
            .encounter_history
            .summaries()
            .iter()
            .find(|s| s.encounter_id == encounter_id as u64)
    }
}
