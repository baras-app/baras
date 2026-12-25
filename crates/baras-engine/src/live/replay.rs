use std::time::Instant;

use chrono::{NaiveDateTime, TimeDelta};

use super::runner::{OnStep, Runner};
use crate::game_time::GameTime;
use crate::log::{CombatEvent, Events, LogError};

/// A finished log whose lines come when they are due
pub(super) struct Replay {
    events: Events,
    /// Not due yet
    next: Option<Result<CombatEvent, LogError>>,
    speed: f64,
    /// The first line's time, and when it was played
    began: Option<(NaiveDateTime, Instant)>,
    pub over: bool,
}

impl Replay {
    pub fn new(events: Events, speed: f64) -> Self {
        Self {
            events,
            next: None,
            speed,
            began: None,
            over: false,
        }
    }

    pub fn dropped(&self) -> u64 {
        self.events.dropped()
    }

    pub fn update(&mut self, runner: &mut Runner, at: Instant, on_step: OnStep<'_>) -> Result<(), LogError> {
        while let Some(line) = self.next.take().or_else(|| self.events.next()) {
            if let Ok(next) = &line {
                let (first_line, played) = *self.began.get_or_insert((next.timestamp, at));
                let passed = at.saturating_duration_since(played).as_secs_f64() * self.speed;
                let now = TimeDelta::try_milliseconds((passed * 1000.0) as i64)
                    .and_then(|passed| first_line.checked_add_signed(passed))
                    .unwrap_or(NaiveDateTime::MAX);
                if next.timestamp > now {
                    self.next = Some(line);
                    runner.tick(GameTime::from_log(now), on_step);
                    return Ok(());
                }
            }
            runner.line(line?, on_step);
        }
        if !self.over {
            self.over = true;
            runner.finish(on_step);
        }
        Ok(())
    }
}
