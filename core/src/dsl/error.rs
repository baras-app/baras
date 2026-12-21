//! Error types for DSL definition loading

use thiserror::Error;

/// Errors during DSL definition loading and saving
#[derive(Debug, Error)]
pub(crate) enum DslError {
    #[error(
        "timer '{timer}' of boss '{boss}' uses wait_for_ability: it may not drive phases, counters, conditions or other timers, nor start or end on other timers"
    )]
    DynamicTimerFeedsState { boss: String, timer: String },

    #[error("failed to serialize configuration")]
    Serialize(#[from] toml::ser::Error),
}
