//! One window of a per-occurrence challenge, and how a challenge value fills them

use std::collections::HashMap;

use chrono::NaiveDateTime;

use super::challenge::ChallengeValue;

/// A stretch of time during which a per-occurrence challenge's scope was active
#[derive(Debug, Clone)]
pub struct ChallengeOccurrence {
    pub start: NaiveDateTime,
    /// `None` while the window is open
    pub end: Option<NaiveDateTime>,
    pub value: i64,
    pub by_player: HashMap<i64, i64>,
}

impl ChallengeOccurrence {
    /// Seconds from start to end, or to `now` while open
    pub fn duration_secs(&self, now: NaiveDateTime) -> f32 {
        let end = self.end.unwrap_or(now);
        (end.signed_duration_since(self.start).num_milliseconds() as f32 / 1000.0).max(0.0)
    }
}

impl ChallengeValue {
    /// Start a window unless one is already open
    pub(super) fn open_occurrence(&mut self, at: NaiveDateTime) {
        if self.per_occurrence && self.occurrences.last().is_none_or(|o| o.end.is_some()) {
            self.occurrences.push(ChallengeOccurrence {
                start: at,
                end: None,
                value: 0,
                by_player: HashMap::new(),
            });
        }
    }

    pub(super) fn close_occurrence(&mut self, at: NaiveDateTime) {
        if let Some(o) = self.occurrences.last_mut()
            && o.end.is_none()
        {
            o.end = Some(at);
        }
    }

    /// Count one contribution toward the total and, when tracking occurrences,
    /// its window. A contribution can arrive on the event that opens the scope,
    /// before condition tracking runs, so it opens the window itself. With no
    /// event time (end-of-fight flush) or after finalize (`open_new` false), it
    /// goes to the last window.
    pub(super) fn credit(&mut self, entity_id: i64, amount: i64, at: Option<NaiveDateTime>, open_new: bool) {
        self.value += amount;
        self.event_count += 1;
        *self.by_player.entry(entity_id).or_insert(0) += amount;
        if !self.per_occurrence {
            return;
        }
        if open_new && let Some(at) = at {
            self.open_occurrence(at);
        }
        if let Some(o) = self.occurrences.last_mut() {
            o.value += amount;
            *o.by_player.entry(entity_id).or_insert(0) += amount;
        }
    }
}
