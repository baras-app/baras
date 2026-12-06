//! How a model-driven bar moves, holds at "~0" and drops: the `ShownBar` side of `ActiveTimer`

use chrono::NaiveDateTime;

use super::super::shown::{BarChange, DROP_LINGER_MS, ShownBar};
use super::{ActiveTimer, secs_until};

impl ActiveTimer {
    /// A model-driven bar takes the display mode at each (re)start: shown through a `ShownBar` when
    /// smoothing is on (window 1 GCD unless set), else the raw forecast
    pub fn apply_display(&mut self, display: baras_types::TimerDisplay, window_gcds: Option<f32>) {
        self.shown = display
            .smooth_model_bars
            .then(|| ShownBar::new(self.started_at, self.expires_at, window_gcds.unwrap_or(1.0)));
    }

    /// The boss model moved this bar's forecast. A bar started this instant shows it as is; any other
    /// goes through its `ShownBar`
    pub fn move_end(&mut self, end: NaiveDateTime, now: NaiveDateTime) {
        self.expires_at = end;
        self.duration = (end - self.started_at).to_std().unwrap_or_default();
        if self.started_at == now
            && let Some(shown) = &mut self.shown
        {
            shown.reset(now, end);
            return;
        }
        self.follow_forecast(now);
    }

    /// Let the shown bar follow the forecast at `now` (every forecast move and every tick)
    pub fn follow_forecast(&mut self, now: NaiveDateTime) {
        let cued = self.has_cued();
        let Some(shown) = &mut self.shown else { return };
        // once its audio has played the bar is locked, both ways, until its hold at zero runs out.
        // Not a bar waiting in a block: the turn went to another, it counts to the pool's next one
        let waits_in_block = self.block != 0 && shown.is_later(self.expires_at);
        if cued && !shown.hold_over(now) && !waits_in_block {
            return;
        }
        let change = match self.block {
            0 => shown.update(self.expires_at, now),
            _ => shown.update_unheld(self.expires_at, now),
        };
        match change {
            BarChange::Unchanged => {}
            BarChange::Over => self.over = true,
            // a bar whose cue point moved ahead of now cues again
            BarChange::Moved if self.shown_end() > now => {
                self.shown_expiry_fired = false;
                // countdown and offset only when a full one fits again: never a partial repeat
                if secs_until(self.shown_end(), now) > self.countdown_start.max(self.audio_offset) as f32 {
                    self.audio_offset_fired = false;
                    self.countdown_announced = [false; 10];
                }
            }
            BarChange::Moved => {}
        }
    }

    /// The offset sound or a countdown number has played
    fn has_cued(&self) -> bool {
        self.audio_offset_fired || self.countdown_announced.contains(&true)
    }

    /// The shown zero plays the sound: on expiry, or the offset sound a jump past its point skipped
    pub(crate) fn zero_plays_audio(&mut self) -> bool {
        let play = self.audio_enabled && (self.audio_offset == 0 || !self.audio_offset_fired);
        self.audio_offset_fired = true;
        play
    }

    /// The awaited cast came: the bar ends now
    pub fn end_at_cast(&mut self, now: NaiveDateTime) {
        self.expires_at = now;
        if let Some(shown) = &mut self.shown {
            shown.reset(self.started_at, now);
            self.over = true;
        }
    }

    /// The boss model dropped the ability: show the X
    pub fn drop_at(&mut self, now: NaiveDateTime) {
        self.dropped_at = Some(now);
    }

    pub fn is_dropped(&self) -> bool {
        self.dropped_at.is_some()
    }

    /// The X has been shown for its GCD
    pub fn drop_done(&self, now: NaiveDateTime) -> bool {
        self.dropped_at
            .is_some_and(|at| now >= at + chrono::Duration::milliseconds(DROP_LINGER_MS))
    }

    /// The zero the player sees
    pub fn shown_end(&self) -> NaiveDateTime {
        self.shown.as_ref().map_or(self.expires_at, ShownBar::zero)
    }

    /// Seconds left on the bar the player sees; a dropped bar holds still at its drop
    pub fn shown_remaining_secs(&self, now: NaiveDateTime) -> f32 {
        secs_until(self.shown_end(), self.dropped_at.map_or(now, |at| now.min(at)))
    }

    /// Width of the shaded zone before the zero (0 without one)
    pub fn window_secs(&self) -> f32 {
        match &self.shown {
            Some(shown) => shown.window_secs(),
            None => (self.expires_at - self.window_start()).num_milliseconds() as f32 / 1000.0,
        }
    }

    /// At zero, waiting for the cast (labelled "~0"), until the next tick settles the hold (no gap between the hold's
    /// limit and that tick)
    pub fn is_held(&self, now: NaiveDateTime) -> bool {
        !self.over && self.dropped_at.is_none() && self.shown.as_ref().is_some_and(|s| s.zero() <= now)
    }

    /// Length of the bar the player sees, from its start to the shown zero
    pub fn shown_total_secs(&self) -> f32 {
        (self.shown_end() - self.started_at).num_milliseconds().max(0) as f32 / 1000.0
    }

    /// Where the shaded zone starts (the shown zero without one)
    pub fn window_start(&self) -> NaiveDateTime {
        match &self.shown {
            Some(shown) => shown.window_start(),
            // a fixed timer's authored window, never before the bar started
            None => (self.expires_at - self.fixed_window).max(self.started_at),
        }
    }

    /// Seconds this bar still blocks an ability-queue entry, as the player sees it; a queued bar
    /// or an X blocks nothing
    pub fn blocker_secs(&self, now: NaiveDateTime) -> Option<f32> {
        (!self.is_queued && !self.is_dropped()).then(|| self.shown_remaining_secs(now))
    }
}
