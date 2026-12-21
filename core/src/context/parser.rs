use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::NaiveDateTime;
use tokio::sync::RwLock;
use tracing;

use crate::combat_log::{CombatEvent, Reader};
use crate::context::{AppConfig, parse_log_filename};
use crate::dsl::{AreaDefinitions, LoadedBoss};
use crate::effects::{DefinitionSet, EffectTracker};
use crate::encounter::mechanics::react_to_timer_events;
use crate::game_data::effect_type_id;
use crate::signal_processor::{EventProcessor, GameSignal, SignalHandler};
use crate::state::SessionCache;
use crate::storage::{EncounterWriter, EventMetadata, encounter_filename};
use crate::timers::{TimerDefinition, TimerManager};

/// Loads an area's definitions on entry; `None` when it has none.
pub type DefinitionLoader = Box<dyn Fn(i64) -> Option<AreaDefinitions> + Send + Sync>;

/// A parsing session that processes combat events and tracks game state.
///
/// The session maintains:
/// - Event processing pipeline (encounters, metrics)
/// - Effect tracking (HoTs, debuffs, shields for overlay display) - Live mode only
/// - Timer tracking (boss mechanics countdown timers) - Live mode only
/// - Signal handlers for cross-cutting concerns
///
/// In Live mode, effect and timer tracking are enabled for overlay display.
/// In Historical mode, these components are not created to save memory.
pub struct ParsingSession {
    pub current_byte: Option<u64>,
    /// Current line number (for correct line numbering when tailing after subprocess parse)
    pub current_line: Option<u64>,
    pub active_file: Option<PathBuf>,
    pub game_session_date: Option<NaiveDateTime>,
    pub session_cache: Option<SessionCache>,
    processor: EventProcessor,
    signal_handlers: Vec<Box<dyn SignalHandler + Send + Sync>>,
    /// Effect tracker for HoT/debuff/shield overlay display.
    /// Only created in Live mode. None in Historical mode.
    effect_tracker: Option<Arc<Mutex<EffectTracker>>>,
    /// Timer manager for boss/mechanic countdown timers.
    /// Only created in Live mode. None in Historical mode.
    timer_manager: Option<Arc<Mutex<TimerManager>>>,

    // Live parquet writing (for streaming mode)
    /// Directory where encounter parquet files are written
    encounters_dir: Option<PathBuf>,
    /// Current encounter index (continues from subprocess)
    encounter_idx: u32,
    /// Event buffer for current encounter
    encounter_writer: Option<EncounterWriter>,

    /// Callback for loading boss definitions when entering a new area.
    /// Set by the app layer to enable sync loading of definitions.
    definition_loader: Option<Arc<DefinitionLoader>>,
    /// Area whose definitions are installed (0: none)
    definitions_area_id: i64,
    /// One-shot recovery for a log that starts without `AreaEntered`:
    /// `None` until the first event decides whether one is needed
    area_resume: Option<Option<crate::history::AreaResume>>,
    /// Game-time anchor: the highest game time we've seen (monotonic).
    /// Updated via `advance_game_time_anchor()` which ensures this never
    /// moves backward.
    pub last_event_time: Option<NaiveDateTime>,

    /// Monotonic instant when `last_event_time` was last anchored.
    /// Together with `last_event_time`, forms a game-time anchor for interpolation.
    pub last_event_instant: Option<std::time::Instant>,
}

impl ParsingSession {
    /// Compute interpolated game time for smooth timing between log events.
    ///
    /// Takes the last game timestamp and advances it by monotonic wall time
    /// elapsed since we received it. Stays in SWTOR's clock domain.
    pub fn interpolated_game_time(&self) -> Option<NaiveDateTime> {
        let game_time = self.last_event_time?;
        let received_at = self.last_event_instant?;
        let elapsed = received_at.elapsed();
        Some(game_time + chrono::Duration::milliseconds(elapsed.as_millis() as i64))
    }

    /// Advance the game-time anchor to at least `event_timestamp`.
    ///
    /// Uses a monotonic high-water-mark: the new anchor is
    /// `max(event_timestamp, current_interpolated_time)`. This prevents
    /// interpolated game time from jumping backward when a batch of events
    /// arrives, and naturally absorbs processing latency.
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
    /// Creates a Live mode session with effect and timer tracking enabled.
    fn default() -> Self {
        Self::live()
    }
}

impl ParsingSession {
    /// Create a Live mode session with effect and timer tracking.
    pub fn live() -> Self {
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
        }
    }

    /// Create a Historical mode session without effect/timer tracking.
    /// Historical mode doesn't need definition loading (no timers).
    pub fn historical() -> Self {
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
        }
    }

    /// A throwaway session that runs timers on the log's own clock, to replay
    /// the lines of one encounter (see `timers::replay_timers`)
    pub fn timer_replay(timer_manager: TimerManager) -> Self {
        Self {
            timer_manager: Some(Arc::new(Mutex::new(timer_manager))),
            ..Self::historical()
        }
    }

    /// Tick the timers at an explicit game time, between two events of a replay
    pub fn tick_timers_at(&mut self, game_time: NaiveDateTime) {
        if let Some(cache) = &mut self.session_cache {
            let lifecycle = &mut cache.current_encounter_mut().lifecycle;
            if lifecycle.enter_combat_time.is_some() && lifecycle.state == crate::encounter::EncounterState::InCombat {
                lifecycle.update_combat_time(game_time);
            }
        }
        if let (Some(timer_mgr), Some(cache)) = (&self.timer_manager, &self.session_cache) {
            timer_mgr
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .tick_at(game_time, cache.current_encounter());
        }
        self.process_timer_feedback_loop(game_time);
    }

    /// Create a new Live mode parsing session for a log file.
    ///
    /// This is the primary constructor for live file tailing with effect and timer tracking.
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
        }
    }

    /// Set the definition loader callback for sync loading on AreaEntered.
    /// This enables the session to load boss definitions when entering a new area.
    pub fn set_definition_loader(&mut self, loader: Arc<DefinitionLoader>) {
        self.definition_loader = Some(loader);
    }

    /// An area's definitions as `AreaEntered` loads them, for an encounter
    /// of an area other than the current one
    pub fn load_area_definitions(&self, area_id: i64) -> Option<AreaDefinitions> {
        self.definition_loader.as_ref().and_then(|loader| loader(area_id))
    }

    /// The installed boss definitions, if they are `area_id`'s
    pub fn area_bosses(&self, area_id: i64) -> Option<&[LoadedBoss]> {
        let cache = self.session_cache.as_ref()?;
        (area_id != 0 && self.definitions_area_id == area_id).then(|| cache.boss_definitions())
    }

    /// Install an area's bosses and rules into the cache and timer manager
    /// (see `SessionCache::install_area_definitions`)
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

    /// Load and install `area_id`'s definitions; `false` when it has none
    pub fn reload_area_definitions(&mut self, area_id: i64, force: bool) -> bool {
        let Some(defs) = self.load_area_definitions(area_id) else {
            return false;
        };
        self.install_area_definitions(area_id, defs, force);
        true
    }

    /// The current area's definitions after a worker restore, with a start
    /// the worker already recorded in this instance kept fired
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

    /// Register a signal handler to receive game signals
    pub fn add_signal_handler(&mut self, handler: Box<dyn SignalHandler + Send + Sync>) {
        self.signal_handlers.push(handler);
    }

    /// Drop effect tracking for this session. Effects are a live overlay
    /// mechanism; historical opens show encounter data only, so removing the
    /// tracker skips effect evaluation entirely (all consumers handle None).
    pub fn disable_effect_tracking(&mut self) {
        self.effect_tracker = None;
    }

    /// A log that started mid-instance may still be resumed: the lookup has
    /// not ruled it out and no NPC has settled it yet.
    pub fn area_resume_pending(&self) -> bool {
        !matches!(self.area_resume, Some(None))
    }

    /// The entry lines a log resumed after a crash or disconnect never
    /// wrote, once it shows the player is still in the instance the previous
    /// log ended in (see `AreaResume`).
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
            // The log has its area: nothing to recover, now or later
            self.area_resume = Some(None);
            return None;
        }
        let resume = self.area_resume.get_or_insert_with(|| {
            self.active_file
                .as_deref()
                .and_then(crate::history::AreaResume::for_log)
        });
        let resume = resume.as_mut()?;
        // None: still waiting for the player and an NPC to show up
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

    /// Process a single event through the processor and dispatch signals
    pub fn process_event(&mut self, event: CombatEvent) {
        // Advance the game-time anchor (monotonic: never goes backward).
        // This is read by is_session_stale() and interpolated_game_time().
        self.advance_game_time_anchor(event.timestamp);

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

        // Tick combat state FIRST to check timeouts (grace windows, combat timeout).
        // Uses interpolated game time so clock skew between the OS and SWTOR
        // doesn't cause false timeouts.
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
            // Process event to detect phase transitions, boss detection, etc.
            // This updates cache state (including current_phase) before we capture metadata.
            let (signals, event, was_accumulated) = self.processor.process_event(event, cache);

            // Write event to parquet buffer AFTER processing
            // (so metadata captures the updated phase state)
            // Only write events that were accumulated (filters pre-combat, grace window, etc.)
            if was_accumulated && let Some(writer) = &mut self.encounter_writer {
                let mut metadata = EventMetadata::from_cache(cache, self.encounter_idx, event.timestamp);

                let credits = cache.shields.credits();
                if !credits.is_empty() {
                    metadata.shield_credits = Some(credits.to_vec());
                }

                writer.push_event(&event, &metadata);
            }

            // Flush parquet on combat end
            let should_flush = signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. }));

            // Capture timestamp before dispatch (needed for counter triggers)
            let event_timestamp = event.timestamp;

            // ── Timer feedback loop ─────────────────────────────────────────
            //
            // Dispatch signals to timers, then check if timer events (expires,
            // starts, cancels) trigger counter/phase changes. If they do,
            // re-dispatch those new signals and repeat until quiescent.
            //
            // This closes the full interaction loop:
            //   signals → timers → timer events → counters/phases → new signals → timers → ...
            self.dispatch_signals(&signals);
            self.process_timer_feedback_loop(event_timestamp);

            if should_flush {
                self.flush_encounter_parquet();
            }
        }
    }

    /// Flush current encounter buffer to parquet file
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

    /// Enable live parquet writing for streaming mode.
    /// Call after subprocess completes to continue writing encounters.
    pub fn enable_live_parquet(&mut self, encounters_dir: PathBuf, starting_idx: u32) {
        self.encounters_dir = Some(encounters_dir);
        self.encounter_idx = starting_idx;
        self.encounter_writer = Some(EncounterWriter::with_capacity(10_000));
    }

    /// Process multiple events
    pub fn process_events(&mut self, events: Vec<CombatEvent>) {
        let mut all_signals = Vec::new();

        if let Some(cache) = &mut self.session_cache {
            for event in events {
                let (signals, _event, _) = self.processor.process_event(event, cache);
                all_signals.extend(signals);
            }
        }

        self.dispatch_signals(&all_signals);
    }

    fn dispatch_signals(&mut self, signals: &[GameSignal]) {
        // Update timer snapshot on encounter BEFORE dispatching signals,
        // so that timer_time_remaining conditions see current timer state.
        if let (Some(timer_mgr), Some(cache)) = (&self.timer_manager, &mut self.session_cache) {
            let timer_mgr = timer_mgr.lock().unwrap_or_else(|p| p.into_inner());
            let snapshot = timer_mgr.timer_remaining_snapshot();
            drop(timer_mgr);
            let enc = cache.current_encounter_mut();
            enc.mechanics.update_timer_snapshot(snapshot);
        }

        let Some(cache) = &self.session_cache else {
            return;
        };

        // Get current encounter and ensure it has local_player_id from cache
        let encounter = cache.current_encounter();
        let local_player_id = if cache.player_initialized {
            Some(cache.player.id)
        } else {
            None
        };

        // Forward to registered signal handlers
        for handler in &mut self.signal_handlers {
            handler.handle_signals(signals, encounter);
        }

        // Forward to effect tracker (Live mode only)
        if let Some(tracker) = &self.effect_tracker {
            let mut tracker = tracker.lock().unwrap_or_else(|poisoned| {
                tracing::warn!("Effect tracker mutex was poisoned during signal dispatch, recovering");
                poisoned.into_inner()
            });
            tracker.handle_signals_with_player(signals, encounter, local_player_id);
        }

        // Forward to timer manager (Live mode only)
        if let Some(timer_mgr) = &self.timer_manager {
            let mut timer_mgr = timer_mgr.lock().unwrap_or_else(|poisoned| {
                tracing::warn!("Timer manager mutex was poisoned during signal dispatch, recovering");
                poisoned.into_inner()
            });
            // Keep local player in sync from cache. The manager normally learns it
            // from PlayerInitialized/DisciplineChanged signals, but those are consumed
            // by the parse worker when a session is opened mid-file (app restart or
            // historical open) — without this, LocalPlayer-filtered timers never match
            // until the next area transition re-logs disciplines.
            if let Some(pid) = local_player_id {
                timer_mgr.set_local_player_id(pid);
            }
            timer_mgr.handle_signals(signals, encounter);
        }
    }

    /// Timer feedback loop: process counter/phase triggers from timer events until quiescent.
    ///
    /// After `dispatch_signals()` sends signals to the TimerManager, timers may have
    /// expired, started, or been canceled. Those timer events can trigger counter
    /// increments and phase transitions, which produce new signals that are dispatched
    /// back to timers. This loop repeats until no new timer events are produced.
    ///
    /// This closes all cross-system interaction gaps:
    ///   - Timer expires → counter increments → CounterReaches on timer/phase
    ///   - Timer expires → phase transition → PhaseEntered on counter/timer
    ///   - Timer starts → counter/phase → new signals → more timers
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
                break; // No timer events — quiescent
            }

            let Some(cache) = &mut self.session_cache else {
                return;
            };
            let new_signals = react_to_timer_events(cache, &events, timestamp);

            if new_signals.is_empty() {
                break; // No counter/phase reactions — quiescent
            }

            // Dispatch new signals back to timers (may start/expire more timers)
            self.dispatch_signals(&new_signals);

            if iteration == MAX_ITERATIONS - 1 {
                tracing::warn!(
                    "Timer feedback loop hit safety cap ({MAX_ITERATIONS} iterations). \
                     Possible circular timer/counter/phase definition."
                );
            }
        }
    }

    /// Get a shared reference to the effect tracker for overlay queries.
    /// Returns None in Historical mode.
    pub fn effect_tracker(&self) -> Option<Arc<Mutex<EffectTracker>>> {
        self.effect_tracker.as_ref().map(Arc::clone)
    }

    /// Get a shared reference to the timer manager for overlay queries.
    /// Returns None in Historical mode.
    pub fn timer_manager(&self) -> Option<Arc<Mutex<TimerManager>>> {
        self.timer_manager.as_ref().map(Arc::clone)
    }

    /// Tick the combat state, effect tracker, and timer manager.
    ///
    /// Call this periodically (e.g., from the tail loop during idle) to ensure:
    /// - Combat timeout is checked even when no events arrive
    /// - Duration-expired effects and timers are updated
    ///
    /// No-op in Historical mode for effects/timers.
    pub fn tick(&mut self) {
        // Tick combat state for timeout detection (grace windows, combat timeout).
        // Uses interpolated game time to avoid clock skew issues.
        let tick_now = self
            .interpolated_game_time()
            .unwrap_or_else(|| chrono::Local::now().naive_local());
        if let Some(cache) = &mut self.session_cache {
            let signals = crate::signal_processor::tick_combat_state(cache, tick_now);
            if !signals.is_empty() {
                // Check if combat ended - need to flush parquet
                let should_flush = signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. }));

                self.dispatch_signals(&signals);

                // Flush parquet on combat end (same as event-driven path)
                if should_flush {
                    self.flush_encounter_parquet();
                }
            }
        }

        // Tick effect tracker
        if let Some(tracker) = &self.effect_tracker {
            tracker.lock().unwrap_or_else(|p| p.into_inner()).tick();
        }

        // Update combat time so TimeElapsed triggers fire promptly during idle periods.
        // Uses interpolated game time (game clock + monotonic elapsed) instead of
        // system clock to avoid clock skew between SWTOR and the OS.
        if let Some(interp_time) = self.interpolated_game_time()
            && let Some(cache) = &mut self.session_cache
        {
            let lifecycle = &mut cache.current_encounter_mut().lifecycle;
            if lifecycle.enter_combat_time.is_some() && lifecycle.state == crate::encounter::EncounterState::InCombat {
                lifecycle.update_combat_time(interp_time);
            }
        }

        // Tick timer manager
        if let (Some(timer_mgr), Some(cache)) = (&self.timer_manager, &self.session_cache) {
            let mut timer_mgr = timer_mgr.lock().unwrap_or_else(|p| p.into_inner());
            timer_mgr.tick(cache.current_encounter());
        }

        // Run timer feedback loop so timer expirations during tick() can
        // cascade into counter/phase changes and back into timers.
        let feedback_time = self
            .interpolated_game_time()
            .or(self.last_event_time)
            .unwrap_or_else(|| chrono::Local::now().naive_local());
        self.process_timer_feedback_loop(feedback_time);
    }

    /// Update effect definitions (e.g., after config reload). No-op in Historical mode.
    pub fn set_definitions(&self, definitions: DefinitionSet) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_definitions(definitions);
        }
    }

    /// How model-driven timer bars are shown (bars started from now on)
    pub fn set_timer_display(&self, display: baras_types::TimerDisplay) {
        if let Some(timers) = self.timer_manager() {
            timers.lock().unwrap_or_else(|p| p.into_inner()).set_display(display);
        }
    }

    /// The Boss Priority overlay is open; takes effect on the next definitions load
    pub fn set_boss_board(&self, enabled: bool) {
        if let Some(timers) = self.timer_manager() {
            timers
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .set_board_enabled(enabled);
        }
    }

    /// Set player alacrity for effect duration calculations.
    /// No-op in Historical mode (session has no effect tracker).
    pub fn set_effect_alacrity(&self, alacrity_percent: f32) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_alacrity(alacrity_percent);
        }
    }

    /// Set the duration bias adjustment (ms) for effect duration calculations.
    /// No-op in Historical mode (session has no effect tracker).
    pub fn set_effect_latency(&self, latency_ms: i16) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_latency(latency_ms);
        }
    }

    pub fn set_effects_opened_at(&self, last_line: NaiveDateTime, age: chrono::Duration) {
        if let Some(tracker) = &self.effect_tracker
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_opened_at(last_line, age);
        }
    }

    /// Update timer definitions (e.g., after config reload). No-op in Historical mode.
    pub fn set_timer_definitions(&self, definitions: Vec<TimerDefinition>) {
        if let Some(timer_mgr) = &self.timer_manager
            && let Ok(mut timer_mgr) = timer_mgr.lock()
        {
            timer_mgr.set_definitions(definitions);
        }
    }

    /// Update boss definitions (for boss detection and phase tracking).
    /// NOTE: This only updates TimerManager. For full support, use `load_boss_definitions`.
    pub fn set_boss_definitions(&self, bosses: Vec<LoadedBoss>) {
        if let Some(timer_mgr) = &self.timer_manager
            && let Ok(mut timer_mgr) = timer_mgr.lock()
        {
            timer_mgr.load_boss_definitions(bosses);
        }
    }

    /// Finalize the current session after parsing completes.
    ///
    /// Call this after processing all events from a historical file to ensure
    /// the final encounter is added to the encounter history.
    pub fn finalize_session(&mut self) {
        if let Some(cache) = &mut self.session_cache {
            cache.finalize_current_encounter();
        }
    }

    /// Force-end an encounter still InCombat once no more events can arrive.
    ///
    /// A log that stops mid-fight (client quit mid-warzone, crash) has no end
    /// event, so nothing ever closes the encounter. Ends it at the last event
    /// timestamp, dispatches CombatEnded through the signal handlers (so
    /// downstream combat state settles), and flushes its parquet. Used by
    /// historical opens so a truncated encounter reads as completed instead
    /// of ticking forever as live combat.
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

    /// Get the encounters directory path (for querying historical parquet files).
    pub fn encounters_dir(&self) -> Option<&std::path::PathBuf> {
        self.encounters_dir.as_ref()
    }

    /// Get the current encounter writer (for querying live data).
    pub fn encounter_writer(&self) -> Option<&crate::storage::EncounterWriter> {
        self.encounter_writer.as_ref()
    }

    /// The finished encounter's summary in this session's history
    pub fn summary(&self, encounter_id: u32) -> Option<&crate::EncounterSummary> {
        self.session_cache
            .as_ref()?
            .encounter_history
            .summaries()
            .iter()
            .find(|s| s.encounter_id == encounter_id as u64)
    }

    /// Sync timer context from session cache (call after initial file parse).
    ///
    /// Previously this synced area/difficulty to TimerManager's EncounterContext.
    /// Now that context is read directly from CombatEncounter, this is a no-op.
    /// The method is kept for API compatibility.
    pub fn sync_timer_context(&self) {
        // Context is now read directly from CombatEncounter.
        // Encounters get area/difficulty set when they start (see cache.rs start_encounter).
        // No manual sync needed.
    }
}

/// Resolve a log file path, joining with log_directory if relative.
pub fn resolve_log_path(config: &AppConfig, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(&config.log_directory).join(path)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// File Parsing Helper
// ─────────────────────────────────────────────────────────────────────────────

/// Result of parsing a log file
pub struct ParseResult {
    pub events_count: usize,
    pub elapsed_ms: u128,
    pub reader: Reader,
    pub end_pos: u64,
}

/// Parse an entire log file, processing events through the session.
/// Uses streaming to avoid allocating all events at once.
pub async fn parse_file(state: Arc<RwLock<ParsingSession>>) -> Result<ParseResult, String> {
    let timer = std::time::Instant::now();

    let active_path = {
        let s = state.read().await;
        s.active_file.clone().ok_or("invalid file given")?
    };

    let reader = Reader::from(active_path, Arc::clone(&state));

    // Stream-parse: process events one at a time without collecting
    let mut s = state.write().await;
    let session_date = s.game_session_date.unwrap_or_default();
    let (end_pos, events_count) = reader
        .read_log_file_streaming(session_date, |event| {
            s.process_event(event);
        })
        .map_err(|e| format!("failed to parse log file: {}", e))?;

    s.current_byte = Some(end_pos);
    // Sync area context to timer manager (handles mid-session starts)
    s.sync_timer_context();
    drop(s);

    let elapsed_ms = timer.elapsed().as_millis();

    Ok(ParseResult {
        events_count,
        elapsed_ms,
        reader,
        end_pos,
    })
}
