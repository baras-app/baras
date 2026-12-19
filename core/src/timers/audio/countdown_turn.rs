//! One spoken countdown at a time: two counting over each other is noise

use chrono::{Duration, NaiveDateTime};

use crate::timers::TimerKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::timers) enum CountdownOwner {
    Bar(TimerKey),
    Block(u8),
}

/// The countdown being spoken. It runs until its "1" has been said (the next
/// countdown may follow a second behind it); one whose bar went away gives up
/// the turn after two seconds of silence.
#[derive(Debug, Default)]
pub(in crate::timers) struct CountdownTurn {
    running: Option<(CountdownOwner, u8, NaiveDateTime)>,
}

impl CountdownTurn {
    /// Whether `owner` may speak `secs` at `now`. A countdown that is turned
    /// away must stay silent for the rest of its run.
    pub(in crate::timers) fn admit(&mut self, owner: &CountdownOwner, secs: u8, now: NaiveDateTime) -> bool {
        if let Some((holder, last, said_at)) = &self.running {
            let hold = Duration::milliseconds(if *last > 1 { 2000 } else { 700 });
            if holder != owner && now - *said_at < hold {
                return false;
            }
        }
        self.running = Some((owner.clone(), secs, now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> NaiveDateTime {
        NaiveDateTime::default() + Duration::milliseconds(ms)
    }

    #[test]
    fn a_running_countdown_keeps_the_turn_until_it_ends() {
        let (a, b) = (CountdownOwner::Block(1), CountdownOwner::Block(2));
        let mut turn = CountdownTurn::default();
        assert!(turn.admit(&a, 3, at(0)));
        assert!(!turn.admit(&b, 3, at(500)));
        assert!(turn.admit(&a, 2, at(1000)));
        assert!(turn.admit(&a, 1, at(2000)));
        assert!(!turn.admit(&b, 2, at(2500)));
        // the "1" has been said: a countdown a second behind follows on
        assert!(turn.admit(&b, 3, at(2950)));
    }

    #[test]
    fn a_countdown_that_went_quiet_gives_up_the_turn() {
        let (a, b) = (CountdownOwner::Block(1), CountdownOwner::Block(2));
        let mut turn = CountdownTurn::default();
        assert!(turn.admit(&a, 3, at(0)));
        assert!(!turn.admit(&b, 3, at(1900)));
        assert!(turn.admit(&b, 2, at(2000)));
    }
}
