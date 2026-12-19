//! Timer system
//!
//! This module provides:
//! - **Definitions**: Templates that describe timers (loaded from TOML)
//! - **Active instances**: Runtime state of currently running timers
//! - **Manager**: Signal handler that manages timer lifecycle
//!
//! # Timer Types
//!
//! Timers can be triggered by various game events:
//! - Combat start (boss enrage timers)
//! - Ability casts (cooldown tracking)
//! - Effect applications/removals
//! - Boss HP thresholds
//! - Other timers expiring (chaining)

use tracing;

mod active;
mod block_cue;
mod boss_board;
mod countdown_turn;
mod cues;
mod definition;
mod error;
mod events;
pub mod history;
mod manager;
mod matching;
mod preference_fields;
mod preferences;
pub mod reactive;
mod replay;
mod shown;
mod signal_handlers;

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod manager_tests;
#[cfg(test)]
mod preference_fields_tests;
#[cfg(test)]
mod shown_tests;

pub use crate::context::{Cue, FiredAlert};
pub use active::{ActiveTimer, TimerKey, TriggerContext};
pub use boss_board::{BossBoard, BossBoardRow};
pub use definition::{TimerConfig, TimerDefinition, TimerDisplayTarget, TimerTrigger};
pub use error::TimerError;
pub use events::TimerEvents;
pub use manager::TimerManager;
pub use matching::matches_source_target_filters;
pub use preference_fields::{COSMETIC_FIELDS, TimerLook, reset_cosmetic};
pub use preferences::{
    CounterPreference, PhasePreference, PreferencesError, TimerPreference, TimerPreferences, boss_counter_key,
    boss_phase_key, boss_timer_key, standalone_timer_key,
};
pub use replay::{ReplayLines, replay_timers};
pub use shown::{BarChange, ShownBar};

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
