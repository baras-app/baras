//! Boss and ability timers: `TimerManager` owns the running timers, each concern
//! in its own folder with the logic that drives it
//!
//! | Problem with | Look in |
//! |---|---|
//! | A sound, countdown number or alert text | `audio/` |
//! | A timer starting, canceling or not matching its trigger | `signals/`, then `manager.rs` |
//! | A running bar: its time left, refresh, the held "~0" bar | `active/` |
//! | Dynamic (boss model) forecasts, the Boss Priority board | `reactive/` |
//! | Player overrides and what counts as an edit | `preferences/` |
//! | What a timer definition can hold | `definition.rs` |
//! | The Replay tab | `replay.rs` |

use tracing;

mod active;
mod audio;
mod definition;
mod error;
mod manager;
mod preferences;
pub mod reactive;
mod replay;
mod signals;

#[cfg(test)]
mod manager_tests;

pub use crate::context::{Cue, FiredAlert};
pub use active::{ActiveTimer, BarChange, ShownBar, TimerKey, TriggerContext};
pub use definition::{TimerConfig, TimerDefinition, TimerDisplayTarget, TimerTrigger};
pub use error::TimerError;
pub use manager::TimerManager;
pub use preferences::history;
pub use preferences::{
    COSMETIC_FIELDS, CounterPreference, PhasePreference, PreferencesError, TimerLook, TimerPreference,
    TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key, reset_cosmetic, standalone_timer_key,
};
pub use reactive::{BossBoard, BossBoardRow};
pub use replay::{ReplayLines, replay_timers};
pub use signals::{TimerEvents, matches_source_target_filters};

use std::path::Path;

/// Load timer definitions from a TOML file
pub fn load_timers_from_file(path: &Path) -> Result<Vec<TimerDefinition>, String> {
    let content = std::fs::read_to_string(path).map_err(|e| format!("Failed to read timer file {:?}: {}", path, e))?;

    let config: TimerConfig =
        toml::from_str(&content).map_err(|e| format!("Failed to parse timer file {:?}: {}", path, e))?;

    Ok(config.timers)
}

/// Load all timer definitions from a directory (recursively)
pub fn load_timers_from_dir(dir: &Path) -> Result<Vec<TimerDefinition>, String> {
    let mut all_timers = Vec::new();

    if !dir.exists() {
        return Ok(all_timers); // Empty if directory doesn't exist
    }

    let entries = std::fs::read_dir(dir).map_err(|e| format!("Failed to read timer directory {:?}: {}", dir, e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            // Recurse into subdirectories
            match load_timers_from_dir(&path) {
                Ok(timers) => all_timers.extend(timers),
                Err(e) => tracing::warn!(error = %e, "Failed to load timers from subdirectory"),
            }
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            match load_timers_from_file(&path) {
                Ok(timers) => {
                    tracing::info!(count = timers.len(), path = ?path.file_name(), "Loaded timer definitions");
                    all_timers.extend(timers);
                }
                Err(e) => tracing::warn!(error = %e, "Failed to load timer file"),
            }
        }
    }

    Ok(all_timers)
}
