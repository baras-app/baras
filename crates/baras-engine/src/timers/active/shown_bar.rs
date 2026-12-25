//! How a model-driven bar moves, holds at "~0" and drops: the `ShownBar` side of `ActiveTimer`

use chrono::NaiveDateTime;

use super::shown::{BarChange, DROP_LINGER_MS, ShownBar};
use super::{ActiveTimer, secs_until};
use crate::cue::CueState;

impl ActiveTimer {
    /// Shown through a `ShownBar` when smoothing is on (window 1 GCD unless set), else the raw forecast
    pub fn apply_display(&mut self, display: &baras_types::TimerDisplay, window_gcds: Option<f32>) {
        self.shown = display
            .smooth_model_bars
            .then(|| ShownBar::new(self.started_at, self.expires_at, window_gcds.unwrap_or(1.0)));
    }

    /// A bar started this instant shows the new forecast as is; any other goes through its `ShownBar`
    pub(crate) fn move_end(&mut self, end: NaiveDateTime, now: NaiveDateTime) {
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

    /// Every forecast move and every tick
    pub(crate) fn follow_forecast(&mut self, now: NaiveDateTime) {
        let cued = self.has_cued();
        let Some(shown) = &mut self.shown else { return };
        // once its audio has played the bar is locked, both ways, until its hold at zero runs out. Not a bar waiting
        // in a block: the turn went to another, it counts to the pool's next one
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
                if secs_until(self.shown_end(), now) > self.look.countdown_start.max(self.look.audio_offset) as f32 {
                    self.cue = CueState::default();
                    self.countdown_skipped = false;
                }
            }
            BarChange::Moved => {}
        }
    }

    fn has_cued(&self) -> bool {
        self.cue.sound_fired || (!self.countdown_skipped && self.cue.has_counted())
    }

    /// On expiry, or the offset sound a jump past its point skipped
    pub(crate) fn zero_plays_audio(&mut self) -> bool {
        let play = self.look.audio_enabled && (self.look.audio_offset == 0 || !self.cue.sound_fired);
        self.cue.sound_fired = true;
        play
    }

    pub(crate) fn end_at_cast(&mut self, now: NaiveDateTime) {
        self.expires_at = now;
        if let Some(shown) = &mut self.shown {
            shown.reset(self.started_at, now);
            self.over = true;
        }
    }

    pub(crate) fn drop_at(&mut self, now: NaiveDateTime) {
        self.dropped_at = Some(now);
    }

    pub fn is_dropped(&self) -> bool {
        self.dropped_at.is_some()
    }

    pub(crate) fn drop_done(&self, now: NaiveDateTime) -> bool {
        self.dropped_at
            .is_some_and(|at| now >= at + chrono::Duration::milliseconds(DROP_LINGER_MS))
    }

    pub(crate) fn shown_end(&self) -> NaiveDateTime {
        self.shown.as_ref().map_or(self.expires_at, ShownBar::zero)
    }

    /// A dropped bar holds still at its drop
    pub fn shown_remaining_secs(&self, now: NaiveDateTime) -> f32 {
        secs_until(self.shown_end(), self.dropped_at.map_or(now, |at| now.min(at)))
    }

    /// 0 without one
    pub fn window_secs(&self) -> f32 {
        match &self.shown {
            Some(shown) => shown.window_secs(),
            None => (self.expires_at - self.window_start()).num_milliseconds() as f32 / 1000.0,
        }
    }

    /// Labeled "~0" until the next tick settles the hold (no gap between the hold's limit and that tick)
    pub fn is_held(&self, now: NaiveDateTime) -> bool {
        !self.over && self.dropped_at.is_none() && self.shown.as_ref().is_some_and(|s| s.zero() <= now)
    }

    #[cfg(test)]
    pub(crate) fn shown_total_secs(&self) -> f32 {
        (self.shown_end() - self.started_at).num_milliseconds().max(0) as f32 / 1000.0
    }

    /// The shown zero without one
    pub(crate) fn window_start(&self) -> NaiveDateTime {
        match &self.shown {
            Some(shown) => shown.window_start(),
            // never before the bar started
            None => (self.expires_at - self.fixed_window).max(self.started_at),
        }
    }
}
