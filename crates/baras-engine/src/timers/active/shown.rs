//! The boss model's forecast moves while a bar runs. `ShownBar` turns each forecast into the bar on screen: a fixed
//! shaded window before the zero, small moves ignored, late moves near the end absorbed as a hold at zero ("~0"), a
//! jump only for large moves. Every cue follows the shown bar, never the forecast.

use crate::game_time::GameTime;
use jiff::SignedDuration;

use crate::dsl::seconds::bounded;

const GCD_MS: i64 = (baras_types::BOSS_GCD_SECS * 1000.0) as i64;
const DEADBAND_MS: i64 = 750;
/// Under `NEAR_MS` left, a later forecast up to this far past the shown zero becomes a hold
const LATE_ABSORB_MS: i64 = 3 * GCD_MS;
const HOLD_LIMIT_MS: i64 = 3 * GCD_MS;
const NEAR_MS: i64 = 10_000;
pub(crate) const DROP_LINGER_MS: i64 = GCD_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarChange {
    Unchanged,
    /// Cues re-arm
    Moved,
    /// The hold ran out with the forecast already past
    Over,
}

#[derive(Debug, Clone)]
pub struct ShownBar {
    started_at: GameTime,
    zero: GameTime,
    window: SignedDuration,
}

impl ShownBar {
    pub fn new(started_at: GameTime, zero: GameTime, window_gcds: f32) -> Self {
        Self {
            started_at,
            zero,
            window: SignedDuration::from_millis((bounded(window_gcds).max(0.0) * GCD_MS as f32).round() as i64),
        }
    }

    pub fn update(&mut self, forecast: GameTime, now: GameTime) -> BarChange {
        if self.hold_over(now) {
            // judged at the hold's limit, not at the line that reported it (logs and live clocks differ in density)
            if forecast > self.zero + SignedDuration::from_millis(HOLD_LIMIT_MS) {
                self.zero = forecast;
                return BarChange::Moved;
            }
            return BarChange::Over;
        }
        // always against the shown zero, so drift adds up
        let gap = forecast - self.zero;
        if forecast.millis_since(self.zero).abs() < DEADBAND_MS {
            return BarChange::Unchanged;
        }
        let absorbed = if gap < SignedDuration::ZERO {
            forecast >= self.zero - self.window
        } else {
            self.zero - now <= SignedDuration::from_millis(NEAR_MS)
                && gap <= SignedDuration::from_millis(LATE_ABSORB_MS)
        };
        if absorbed {
            return BarChange::Unchanged;
        }
        self.zero = forecast;
        BarChange::Moved
    }

    /// A later forecast shows at once (a bar waiting in a block counts to the pool's next turn)
    pub fn update_unheld(&mut self, forecast: GameTime, now: GameTime) -> BarChange {
        if self.is_later(forecast) {
            self.zero = forecast;
            return BarChange::Moved;
        }
        self.update(forecast, now)
    }

    pub(crate) fn is_later(&self, forecast: GameTime) -> bool {
        forecast.millis_since(self.zero) >= DEADBAND_MS
    }

    /// The awaited cast came or the timer restarted
    pub(crate) fn reset(&mut self, started_at: GameTime, zero: GameTime) {
        self.started_at = started_at;
        self.zero = zero;
    }

    pub(crate) fn zero(&self) -> GameTime {
        self.zero
    }

    /// Never before the bar did
    pub(crate) fn window_start(&self) -> GameTime {
        (self.zero - self.window).max(self.started_at)
    }

    pub fn window_secs(&self) -> f32 {
        self.zero.secs_since(self.window_start())
    }

    pub(crate) fn hold_over(&self, now: GameTime) -> bool {
        now >= self.zero + SignedDuration::from_millis(HOLD_LIMIT_MS)
    }

    pub fn is_held(&self, now: GameTime) -> bool {
        self.zero <= now && now < self.zero + SignedDuration::from_millis(HOLD_LIMIT_MS)
    }
}
