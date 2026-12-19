//! What happened to timers, by definition id

/// Timer ids that started, expired or were canceled over a signal or a batch
#[derive(Debug, Default, Clone)]
pub struct TimerEvents {
    pub expired: Vec<String>,
    pub started: Vec<String>,
    pub canceled: Vec<String>,
}

impl TimerEvents {
    pub fn is_empty(&self) -> bool {
        self.expired.is_empty() && self.started.is_empty() && self.canceled.is_empty()
    }

    pub(in crate::timers) fn clear(&mut self) {
        self.expired.clear();
        self.started.clear();
        self.canceled.clear();
    }

    /// Move everything out of `other` onto the end of this
    pub(in crate::timers) fn drain_from(&mut self, other: &mut Self) {
        self.expired.append(&mut other.expired);
        self.started.append(&mut other.started);
        self.canceled.append(&mut other.canceled);
    }
}
