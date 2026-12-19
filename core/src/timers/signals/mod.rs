//! From game signals to timers: `handlers` picks the timers a signal starts or cancels,
//! `matching` checks a definition's filters and whether it is active, `events` records
//! what started, expired and was canceled.

mod events;
pub(in crate::timers) mod handlers;
pub(in crate::timers) mod matching;

pub use events::TimerEvents;
pub use matching::matches_source_target_filters;
