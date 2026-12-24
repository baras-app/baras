//! Turns a log's events into fights, signals, timers and effects. One owner, no clock and no lock of its own:
//! whoever drives it says what time it is.

mod checkpoint;
mod clock;
mod definitions;
mod encounter_part;
mod fight;
mod pvp;
mod session;
mod step;
mod views;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use baras_types::TimerDisplay;
use chrono::NaiveDateTime;

use crate::combat_log::CombatEvent;
use crate::effects::tracker::EffectView;
use crate::effects::{DefinitionSet, DisplayTarget, EffectTracker, NewTargetInfo};
use crate::encounter::lifecycle::{end_open_combat, ends_quietly_at, open_with, tick_combat_state};
use crate::encounter::mechanics::{react_to_time, react_to_timer_events};
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::EncounterSummary;
use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::effect_type_id;
use crate::history::AreaResume;
use crate::signal_processor::{EventProcessor, GameSignal};
use crate::state::SessionCache;
use crate::timers::{TimerBar, TimerManager, TimerPreferences};

use clock::EngineClock;
use encounter_part::EncounterPart;

pub use crate::context::{AlertText, Cue, CueKind, CueSource, GameTime};
#[doc(hidden)]
pub use checkpoint::Checkpoint;
pub use definitions::{AreaLoader, DefinitionsError, Effects, Encounters, TimerScope};
pub use fight::{EffectStacks, FightView, SeenPhase};
pub use pvp::PvpView;
pub use session::{AreaView, PlayerView};
pub use step::{ClosedPull, Opening, Step};

/// Rounds in which timers move phases and counters, which move timers again
const MAX_FEEDBACK_ROUNDS: usize = 10;

/// Timer ends run between two lines or ticks
const MAX_MOMENTS: usize = 500;

#[derive(Default)]
pub struct Engine {
    cache: SessionCache,
    processor: EventProcessor,
    clock: EngineClock,
    encounters: Option<EncounterPart>,
    effects: Option<EffectTracker>,
    resume: Option<AreaResume>,
    /// The next line ended a pull before the checkpoint this engine goes on from, and is the first of the next one:
    /// whether it starts its combat
    reopens: Option<bool>,
}

const _: fn() = || {
    fn shared_between_threads<T: Send + Sync>() {}
    shared_between_threads::<Engine>();
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The log has not said where the player is
    NoArea,
    NoDefinitions {
        area_id: i64,
    },
    Ready {
        area_id: i64,
    },
}

impl Engine {
    /// Finds fights and their numbers. Bosses, phases and timers need `with_encounters`, effects `with_effects`
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_encounters(mut self, encounters: Encounters) -> Self {
        let mut part = EncounterPart::new(encounters);
        part.enter_area(self.cache.current_area.area_id, &mut self.cache);
        self.encounters = Some(part);
        self
    }

    pub fn with_effects(mut self, effects: Effects) -> Self {
        self.effects = Some(effects.into_tracker());
        self
    }

    /// For a log that starts mid-instance: what the log before it says about where the player is
    pub fn with_area_resume(mut self, resume: AreaResume) -> Self {
        self.resume = Some(resume);
        self
    }

    /// Bosses given instead of loaded: entering an area changes nothing
    pub(crate) fn with_timers(timers: TimerManager, bosses: Vec<crate::dsl::LoadedBoss>) -> Self {
        let mut engine = Self::new();
        engine.encounters = Some(EncounterPart::with_bosses(timers, bosses, &mut engine.cache));
        engine
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Running
    // ═══════════════════════════════════════════════════════════════════════

    /// A whole log, from its first event to `finish`. `on_step` sees the engine as it is after each step.
    pub fn run<E>(
        &mut self,
        events: impl IntoIterator<Item = Result<CombatEvent, E>>,
        mut on_step: impl FnMut(&Self, &Step),
    ) -> Result<(), E> {
        for event in events {
            let step = self.push(event?);
            step.before.iter().for_each(|before| on_step(self, before));
            on_step(self, &step);
        }
        let step = self.finish();
        on_step(self, &step);
        Ok(())
    }

    /// For finished logs: the line's own time is the only clock.
    pub fn push(&mut self, event: CombatEvent) -> Step {
        self.step(event, None)
    }

    /// For a log being written. `now` is the game's time by the caller's clock, never before the line.
    pub fn push_live(&mut self, event: CombatEvent, now: GameTime) -> Step {
        self.step(event, Some(now))
    }

    /// Lets time pass: at least every 100 ms, also between the lines of a burst. Does nothing before the first line.
    pub fn tick(&mut self, now: GameTime) -> Step {
        let mut step = Step::default();
        if self.clock.known().is_none() {
            return step;
        }
        self.run_due(now.naive(), &mut step);
        let now = self.clock.advance(now.naive());
        self.time_out_combat(now, &mut step);
        self.run_parts(now, &mut step);
        self.finished(step)
    }

    /// The timer replay's tick: a finished log's fights end at its lines, never in between
    pub(crate) fn tick_parts(&mut self, now: NaiveDateTime) -> Step {
        let mut step = Step::default();
        self.run_due(now, &mut step);
        let now = self.clock.advance(now);
        self.run_parts(now, &mut step);
        self.finished(step)
    }

    /// No more lines will come: closes a fight still open, including one that waits out its grace window.
    pub fn finish(&mut self) -> Step {
        let mut step = Step::default();
        if let Some(last_line) = self.clock.known()
            && let Some(ended) = end_open_combat(&mut self.cache, last_line)
        {
            self.dispatch(vec![ended], last_line, &mut step);
        }
        self.finished(step)
    }

    /// Everything to say and show since the last call. Asking changes no timer and no effect.
    pub fn take_cues(&mut self) -> Vec<Cue> {
        let mut cues = self.effects.as_mut().map(EffectTracker::take_cues).unwrap_or_default();
        if let Some(part) = &mut self.encounters {
            cues.extend(part.timers.take_cues());
        }
        cues
    }

    /// Players the local player put an effect on, for raid frames
    pub fn take_new_targets(&mut self) -> Vec<NewTargetInfo> {
        self.effects
            .as_mut()
            .map(EffectTracker::take_new_targets)
            .unwrap_or_default()
    }

    /// The lines already in the log are read: what they left to say is dropped, and so are effects over by
    /// `opened_at`. Pass the last line's time while a fight is open. Time itself stays at the last line: `opened_at` is
    /// worked out from the file's age, and one that is too high would run ahead of the game from then on.
    pub fn caught_up(&mut self, opened_at: GameTime) {
        let (Some(now), Some(last_line)) = (self.clock.now(), self.clock.known()) else {
            return;
        };
        if let Some(effects) = &mut self.effects {
            let age = (opened_at.naive() - last_line).max(chrono::Duration::zero());
            effects.set_opened_at(last_line, age);
            effects.tick_at(now);
        }
        self.take_cues();
    }

    /// `now`: only for a log being written
    fn step(&mut self, event: CombatEvent, now: Option<GameTime>) -> Step {
        if let Some(starts_combat) = self.reopens.take() {
            return self.reopen(event, now, starts_combat);
        }
        let before = match self.resumed_entry(&event) {
            Some((previous, entry)) => {
                let before = entry.into_iter().map(|line| self.run_line(line, now)).collect();
                self.cache.missing_area = false;
                self.cache.resumed_from = Some(previous);
                before
            }
            None => Vec::new(),
        };
        Step {
            before,
            ..self.run_line(event, now)
        }
    }

    /// The entry lines a crash or disconnect kept out of the log, once it shows the player still is in the previous
    /// log's instance
    fn resumed_entry(&mut self, event: &CombatEvent) -> Option<(String, [CombatEvent; 2])> {
        let resume = self.resume.as_mut()?;
        if matches!(
            event.effect.type_id,
            effect_type_id::AREAENTERED | effect_type_id::DISCIPLINECHANGED
        ) {
            return None;
        }
        if self.cache.current_area.area_id != 0 {
            self.resume = None;
            return None;
        }
        let answer = resume.entry_events(event)?;
        let previous = resume.previous_log().to_owned();
        self.resume = None;
        let entry = answer.ok()?;
        tracing::info!(
            previous,
            "Log started mid-session: resumed the previous log's area and player"
        );
        Some((previous, entry))
    }

    fn run_line(&mut self, event: CombatEvent, now: Option<GameTime>) -> Step {
        let mut step = Step::default();
        let at = event.timestamp;
        self.run_due(at, &mut step);
        self.clock.line(at);
        // Before the line itself, so it is read with the new area's bosses and rules
        if event.effect.type_id == effect_type_id::AREAENTERED
            && let Some(part) = &mut self.encounters
        {
            part.enter_area(event.effect.effect_id, &mut self.cache);
        }
        if let Some(now) = now {
            let now = self.clock.advance(now.naive());
            self.time_out_combat(now, &mut step);
        }
        let (signals, event, recorded) = self.processor.process_event(event, &mut self.cache);
        self.dispatch(signals, at, &mut step);
        step.event = Some(event);
        step.recorded = recorded;
        self.finished(step)
    }

    /// Only what the line does to the pull it opens: the session has the rest from before the checkpoint
    fn reopen(&mut self, event: CombatEvent, now: Option<GameTime>, starts_combat: bool) -> Step {
        let at = event.timestamp;
        self.clock.line(at);
        if let Some(now) = now {
            self.clock.advance(now.naive());
        }
        let started = open_with(&event, &mut self.cache, starts_combat);
        let credits = self.cache.shields.credits().to_vec();
        if !credits.is_empty() {
            self.cache.current_encounter_mut().metrics.credit_shielding(&credits);
        }
        let mut step = Step::default();
        self.dispatch(started.into_iter().collect(), at, &mut step);
        step.event = Some(event);
        step.recorded = true;
        self.finished(step)
    }

    /// Everything due by `until` in order of time, each at its own time: a finished log and a live one, whose ticks come
    /// in between, get the same fight
    fn run_due(&mut self, until: NaiveDateTime, step: &mut Step) {
        let mut last = None;
        let mut rounds = 0;
        for _ in 0..MAX_MOMENTS {
            let Some(at) = self.next_moment(until) else { return };
            rounds = if last == Some(at) { rounds + 1 } else { 0 };
            if rounds > MAX_FEEDBACK_ROUNDS {
                break;
            }
            last = Some(at);
            self.run_moment(at, step);
        }
        tracing::warn!("Too many timer ends at once. Possible circular timer definition.");
    }

    /// The next end of a fixed timer, or the next combat time something waits for
    fn next_moment(&self, until: NaiveDateTime) -> Option<NaiveDateTime> {
        let part = self.encounters.as_ref()?;
        let encounter = self.cache.current_encounter();
        let next = part.timers.next_end().into_iter();
        let at = next.chain(part.next_combat_time(&encounter.lifecycle)).min()?;
        // A timer set back to combat start can end before the line that started it
        let at = at.max(self.clock.known()?);
        // A fight that ends for lack of lines is over by then: its last timers wait for the line or tick that ends it
        (at <= until && ends_quietly_at(encounter).is_none_or(|end| at < end)).then_some(at)
    }

    fn run_moment(&mut self, at: NaiveDateTime, step: &mut Step) {
        let now = self.clock.advance(at);
        if let Some(part) = &self.encounters {
            part.update_timer_snapshot(&mut self.cache, at);
        }
        let signals = react_to_time(&mut self.cache, at);
        if !signals.is_empty() {
            self.dispatch(signals, at, step);
        }
        if let Some(part) = &mut self.encounters {
            part.timers.run_out(at, now, self.cache.current_encounter());
        }
        self.feed_back(at, step);
    }

    fn time_out_combat(&mut self, now: NaiveDateTime, step: &mut Step) {
        let signals = tick_combat_state(&mut self.cache, now);
        if !signals.is_empty() {
            self.dispatch(signals, now, step);
        }
    }

    fn run_parts(&mut self, now: NaiveDateTime, step: &mut Step) {
        if let Some(effects) = &mut self.effects {
            effects.tick_at(now);
            effects.remember_uptime_icons();
        }
        // Before the timers: those that start on combat time read it
        let lifecycle = &mut self.cache.current_encounter_mut().lifecycle;
        if lifecycle.state == EncounterState::InCombat {
            lifecycle.update_combat_time(now);
        }
        if let Some(part) = &mut self.encounters {
            let known = self.clock.known().unwrap_or(now);
            part.timers.tick_at(now, known, self.cache.current_encounter());
        }
        self.feed_back(now, step);
    }

    fn dispatch(&mut self, signals: Vec<GameSignal>, at: NaiveDateTime, step: &mut Step) {
        if let Some(part) = &self.encounters {
            part.update_timer_snapshot(&mut self.cache, at);
        }
        self.hand_out(signals, step);
        self.feed_back(at, step);
    }

    fn hand_out(&mut self, signals: Vec<GameSignal>, step: &mut Step) {
        let (Some(now), Some(known)) = (self.clock.now(), self.clock.known()) else {
            return;
        };
        let encounter = self.cache.current_encounter();
        let local_player_id = self.cache.player_initialized.then_some(self.cache.player.id);
        // Also without signals: effects settle a multi-target refresh by the time that has passed
        if let Some(effects) = &mut self.effects {
            effects.handle_signals(&signals, encounter, local_player_id, now);
        }
        if let Some(part) = &mut self.encounters
            && !signals.is_empty()
        {
            if let Some(id) = local_player_id {
                part.timers.set_local_player_id(id);
            }
            part.timers.handle_signals(&signals, encounter, now, known);
        }
        match step.signals.is_empty() {
            true => step.signals = signals,
            false => step.signals.extend(signals),
        }
    }

    /// Timers that started, ended or were canceled move phases and counters, whose signals go to the timers again.
    /// After every `hand_out`, which clears the timers' list first.
    fn feed_back(&mut self, at: NaiveDateTime, step: &mut Step) {
        for _ in 0..MAX_FEEDBACK_ROUNDS {
            let Some(part) = &mut self.encounters else {
                return;
            };
            let events = part.timers.take_batch_events();
            if events.is_empty() {
                return;
            }
            part.update_timer_snapshot(&mut self.cache, at);
            let signals = react_to_timer_events(&mut self.cache, &events, at);
            if signals.is_empty() {
                return;
            }
            self.hand_out(signals, step);
        }
        tracing::warn!(
            "Timer feedback stopped after {MAX_FEEDBACK_ROUNDS} rounds. Possible circular timer/counter/phase \
             definition."
        );
    }

    fn finished(&mut self, mut step: Step) -> Step {
        if let Some(part) = &mut self.encounters {
            part.end_step();
        }
        step.closed = ClosedPull::find(&step.signals, step.recorded);
        step
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Views
    // ═══════════════════════════════════════════════════════════════════════

    /// `None` before the first line
    pub fn now(&self) -> Option<GameTime> {
        self.clock.now().map(GameTime::from_log)
    }

    pub fn status(&self) -> Status {
        match (self.cache.current_area.area_id, &self.encounters) {
            (0, _) => Status::NoArea,
            (area_id, Some(part)) if part.has_definitions() => Status::Ready { area_id },
            (area_id, _) => Status::NoDefinitions { area_id },
        }
    }

    /// The fight going on, or waiting out its grace window
    pub fn fight(&self) -> Option<FightView<'_>> {
        self.view(self.cache.current_encounter())
            .filter(|_| self.cache.current_encounter().lifecycle.is_active())
    }

    /// The one going on, else the last one that ended. None right after `resume`, which only brings back `fights`
    pub fn latest_fight(&self) -> Option<FightView<'_>> {
        self.view(self.cache.last_combat_encounter()?)
    }

    fn view<'a>(&'a self, encounter: &'a CombatEncounter) -> Option<FightView<'a>> {
        Some(FightView::new(
            &self.cache,
            encounter,
            self.now()?,
            self.last_line_at()?,
        ))
    }

    pub fn boss_timers(&self) -> Vec<TimerBar> {
        match (&self.encounters, self.now()) {
            (Some(part), Some(now)) => part.timers.bars(now),
            _ => Vec::new(),
        }
    }

    pub fn effects(&self) -> impl Iterator<Item = EffectView<'_>> {
        self.effects
            .as_ref()
            .zip(self.now())
            .into_iter()
            .flat_map(|(effects, now)| effects.views(now))
    }

    pub fn effects_on(&self, target: DisplayTarget) -> impl Iterator<Item = EffectView<'_>> {
        self.effects()
            .filter(move |view| view.display_targets.contains(&target))
    }

    /// The finished ones, in order
    pub fn fights(&self) -> &[EncounterSummary] {
        self.cache.encounter_history.summaries()
    }

    /// `None` for one that is still going, or that was no real fight
    pub fn finished_fight(&self, encounter_id: u64) -> Option<&EncounterSummary> {
        self.fights().iter().rfind(|fight| fight.encounter_id == encounter_id)
    }

    #[doc(hidden)]
    pub fn cache(&self) -> &SessionCache {
        &self.cache
    }

    pub(crate) fn timers_and_encounter(&mut self) -> Option<(&mut TimerManager, &CombatEncounter)> {
        let part = self.encounters.as_mut()?;
        Some((&mut part.timers, self.cache.current_encounter()))
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Changes while a fight runs
    // ═══════════════════════════════════════════════════════════════════════

    /// Loads the current area again, by the new loader if one is given. The fight keeps its phase, counters and HP;
    /// all boss timers are replaced.
    pub fn reload_encounters(&mut self, loader: Option<Arc<AreaLoader>>) {
        if let Some(part) = &mut self.encounters {
            part.reload(loader, &mut self.cache);
        }
    }

    /// Running effects stay when the new set has their id
    pub fn set_effect_definitions(&mut self, definitions: DefinitionSet) {
        if let Some(effects) = &mut self.effects {
            effects.set_definitions(definitions);
        }
    }

    /// Running bars stay. Phases and counters switched on or off need `reload_encounters`
    pub fn set_timer_preferences(&mut self, preferences: TimerPreferences) {
        if let Some(part) = &mut self.encounters {
            part.timers.set_preferences(preferences);
        }
    }

    /// Running bars stay
    pub fn set_timer_display(&mut self, display: TimerDisplay) {
        if let Some(part) = &mut self.encounters {
            part.timers.set_display(display);
        }
    }

    /// Turning it on takes `reload_encounters`, which reads the boss models
    pub fn set_boss_board(&mut self, enabled: bool) {
        if let Some(part) = &mut self.encounters {
            part.timers.set_board_enabled(enabled);
        }
    }

    pub fn set_alacrity(&mut self, percent: f32) {
        if let Some(effects) = &mut self.effects {
            effects.set_alacrity(percent);
        }
    }

    /// May be negative
    pub fn set_latency(&mut self, ms: i16) {
        if let Some(effects) = &mut self.effects {
            effects.set_latency(ms);
        }
    }

    /// For a finished log whose caller ran `AreaResume::entry_before` ahead of its first line
    pub fn set_resumed_from(&mut self, previous_log: String) {
        self.cache.resumed_from = Some(previous_log);
    }

    /// The player who logs, when the log does not say it (yet)
    pub fn set_player(&mut self, player: &PlayerInfo) {
        self.cache.player.clone_from(player);
        self.cache.player_initialized = player.id != 0;
        if let Some(effects) = &mut self.effects {
            effects.set_player_context(player.id, player.discipline_id);
        }
        if let Some(part) = &mut self.encounters {
            part.timers.set_player_context(player.id, player.discipline_id);
        }
    }
}
