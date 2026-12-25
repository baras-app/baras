//! Boss and ability timers: `TimerManager` owns the running timers, each concern
//! in its own folder with the logic that drives it
//!
//! | Problem with | Look in |
//! |---|---|
//! | A sound, countdown number or alert text | `audio/` |
//! | A timer starting, canceling or not matching its trigger | `signals/`, then `manager.rs` |
//! | Bars that wait for one boss turn | `blocks.rs` |
//! | A dynamic bar that does not move, end or go as the model says | `forecasts.rs` |
//! | What is forgotten when a fight ends | `run.rs` |
//! | A running bar: its time left, refresh, the held "~0" bar | `active/` |
//! | What a UI gets to draw | `bar.rs` |
//! | Dynamic (boss model) forecasts, the Boss Priority board | `reactive/` |
//! | Player overrides and what counts as an edit | `preferences/` |
//! | Which fight a timer belongs to | `definition.rs` |
//! | The Replay tab | `../timer_replay.rs` |

mod active;
mod audio;
mod bar;
mod blocks;
mod definition;
mod error;
mod forecasts;
mod manager;
mod preferences;
pub mod reactive;
mod run;
mod signals;

#[cfg(test)]
mod manager_tests;

pub use active::{ActiveTimer, BarChange, ShownBar, TimerKey, TriggerContext};
pub use bar::{BarForecast, BarState, TimerBar};
pub use definition::{TimerDisplayTarget, TimerTrigger};
pub(crate) use error::TimerError;
pub use manager::TimerManager;
pub(crate) use manager::TimerMode;
pub use preferences::history;
pub use preferences::{
    COSMETIC_FIELDS, CounterPreference, PhasePreference, PreferencesError, TimerLook, TimerPreference,
    TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key, reset_cosmetic,
};
pub use reactive::{BossBoard, BossBoardRow};
