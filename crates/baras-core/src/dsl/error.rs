use thiserror::Error;

#[derive(Debug, Error)]
pub enum DslError {
    #[error("made for a newer version of BARAS (format {version}, this one reads up to {supported}); update to use it")]
    Newer { version: u32, supported: u32 },

    #[error(transparent)]
    Parse(#[from] toml::de::Error),

    #[error(
        "timer '{timer}' of boss '{boss}' uses wait_for_ability: it may not drive phases, counters, conditions or other timers, nor start or end on other timers"
    )]
    DynamicTimerFeedsState { boss: String, timer: String },

    #[error("{item}: {field} = {value} {reason}")]
    BadNumber {
        item: String,
        field: String,
        value: f32,
        reason: &'static str,
    },

    #[error("failed to serialize configuration")]
    Serialize(#[from] toml::ser::Error),
}
