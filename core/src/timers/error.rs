//! Error types for timer operations

use std::path::PathBuf;
use thiserror::Error;

/// Errors during timer definition loading
#[derive(Debug, Error)]
pub(crate) enum TimerError {
    #[error("failed to read boss model {path}")]
    ReadModel {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse boss model {path}")]
    ParseModel {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}
