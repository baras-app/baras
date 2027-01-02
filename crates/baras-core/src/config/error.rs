use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to save configuration")]
    Save(#[source] confy::ConfyError),

    #[error("failed to write configuration: {0}")]
    Write(#[source] std::io::Error),
}
