//! Error types for context operations

use thiserror::Error;

/// Errors during configuration operations
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to load configuration")]
    Load(#[from] confy::ConfyError),

    #[error("failed to save configuration")]
    Save(#[source] confy::ConfyError),

    #[error("failed to write configuration")]
    Write(#[source] std::io::Error),

    #[error("profile '{name}' not found")]
    ProfileNotFound { name: String },

    #[error("maximum profiles reached ({max})")]
    MaxProfilesReached { max: usize },

    #[error("profile name '{name}' already exists")]
    ProfileNameTaken { name: String },

    #[error("failed to create config directory")]
    CreateDir(#[source] std::io::Error),
}
