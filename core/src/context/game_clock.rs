//! Game time between log lines: the last time a line gave, carried forward on the
//! monotonic clock. It never leaves the game's clock domain, so nothing compares
//! the game's clock with the system's.

use std::time::Instant;

use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
pub(crate) struct GameClock {
    /// The highest game time seen (never moves backward)
    anchor: Option<NaiveDateTime>,
    anchored_at: Option<Instant>,
    /// Off for a replay, where game time is the event's own timestamp
    interpolate: bool,
}

impl Default for GameClock {
    fn default() -> Self {
        Self {
            anchor: None,
            anchored_at: None,
            interpolate: true,
        }
    }
}

impl GameClock {
    pub(crate) fn on_event_time() -> Self {
        Self {
            interpolate: false,
            ..Self::default()
        }
    }

    pub(crate) fn is_interpolated(&self) -> bool {
        self.interpolate
    }

    pub(crate) fn anchor(&self) -> Option<NaiveDateTime> {
        self.anchor
    }

    pub(crate) fn now(&self) -> Option<NaiveDateTime> {
        let game_time = self.anchor?;
        if !self.interpolate {
            return Some(game_time);
        }
        let elapsed = self.anchored_at?.elapsed();
        Some(game_time + chrono::Duration::milliseconds(elapsed.as_millis() as i64))
    }

    /// The later of the event and now, so late lines never move time backward and processing delay is absorbed.
    pub(crate) fn advance(&mut self, event_timestamp: NaiveDateTime) {
        if !self.interpolate {
            self.anchor = self.anchor.max(Some(event_timestamp));
            return;
        }
        let now = Instant::now();
        let anchor = match (self.anchor, self.anchored_at) {
            (Some(game_time), Some(at)) => {
                let interpolated = game_time + chrono::Duration::milliseconds(at.elapsed().as_millis() as i64);
                event_timestamp.max(interpolated)
            }
            _ => event_timestamp,
        };
        self.anchor = Some(anchor);
        self.anchored_at = Some(now);
    }
}
