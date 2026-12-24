use std::iter::Peekable;
use std::time::Instant;

use chrono::{NaiveDateTime, TimeDelta};

use super::runner::{OnStep, Runner};
use crate::game_time::GameTime;
use crate::log::{Events, LogError};

/// A finished log whose lines come when they are due
pub(super) struct Replay {
    events: Peekable<Events>,
    speed: f64,
    /// The first line's time, and when it was played
    began: Option<(NaiveDateTime, Instant)>,
    pub over: bool,
}

impl Replay {
    pub fn new(events: Events, speed: f64) -> Self {
        Self {
            events: events.peekable(),
            speed,
            began: None,
            over: false,
        }
    }

    pub fn update(&mut self, runner: &mut Runner, at: Instant, on_step: OnStep<'_>) -> Result<(), LogError> {
        while let Some(next) = self.events.peek() {
            if let Ok(next) = next {
                let (first_line, played) = *self.began.get_or_insert((next.timestamp, at));
                let passed = at.saturating_duration_since(played).as_secs_f64() * self.speed;
                let now = TimeDelta::try_milliseconds((passed * 1000.0) as i64)
                    .and_then(|passed| first_line.checked_add_signed(passed))
                    .unwrap_or(NaiveDateTime::MAX);
                if next.timestamp > now {
                    runner.tick(GameTime::from_log(now), on_step);
                    return Ok(());
                }
            }
            if let Some(event) = self.events.next() {
                runner.line(event?, on_step);
            }
        }
        if !self.over {
            self.over = true;
            runner.finish(on_step);
        }
        Ok(())
    }
}
