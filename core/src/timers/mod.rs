//! Boss and ability timers: `TimerManager` owns the running timers, each concern
//! in its own folder with the logic that drives it
//!
//! | Problem with | Look in |
//! |---|---|
//! | A sound, countdown number or alert text | `audio/` |
//! | A timer starting, canceling or not matching its trigger | `signals/`, then `manager.rs` |
//! | A running bar: its time left, refresh, the held "~0" bar | `active/` |
//! | What a UI gets to draw | `bar.rs` |
//! | Dynamic (boss model) forecasts, the Boss Priority board | `reactive/` |
//! | Player overrides and what counts as an edit | `preferences/` |
//! | What a timer definition can hold | `definition.rs` |
//! | The Replay tab | `replay.rs` |

mod active;
mod audio;
mod bar;
mod definition;
mod error;
mod manager;
mod preferences;
pub mod reactive;
mod replay;
mod signals;

#[cfg(test)]
mod manager_tests;

pub(crate) use crate::context::FiredAlert;
pub use crate::context::{AlertText, Cue, CueKind, CueSource};
pub use active::{ActiveTimer, BarChange, ShownBar, TimerKey, TriggerContext};
pub use bar::{BarForecast, BarState, TimerBar};
pub use definition::{TimerDefinition, TimerDisplayTarget, TimerTrigger};
pub(crate) use error::TimerError;
pub use manager::TimerManager;
pub use preferences::history;
pub use preferences::{
    COSMETIC_FIELDS, CounterPreference, PhasePreference, PreferencesError, TimerLook, TimerPreference,
    TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key, reset_cosmetic, standalone_timer_key,
};
pub use reactive::{BossBoard, BossBoardRow};
pub use replay::{ReplayLines, replay_timers};
pub use signals::{TimerEvents, matches_source_target_filters};
