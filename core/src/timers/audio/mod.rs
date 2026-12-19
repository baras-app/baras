//! When a timer speaks or shows an alert. `cues` is the entry point (`TimerManager::take_cues`):
//! countdown numbers, the sound at its offset or at zero, alert text. Bars in a priority block
//! are silent and `block_cue` speaks for them; `countdown_turn` keeps two countdowns from
//! talking over each other. The countdown and offset rule itself is `context::CueState`,
//! shared with effects.

pub(in crate::timers) mod block_cue;
pub(in crate::timers) mod countdown_turn;
pub(in crate::timers) mod cues;
