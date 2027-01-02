use thiserror::Error;

#[derive(Debug, Error)]
pub enum DslError {
    #[error("made for a newer version of BARAS (format {version}, this one reads up to {supported}); update to use it")]
    Newer { version: u32, supported: u32 },

    #[error(transparent)]
    Parse(#[from] toml::de::Error),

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

impl DslError {
    /// Where in `text` it is, when that is known
    pub(crate) fn line(&self, text: &str) -> Option<usize> {
        match self {
            Self::Parse(e) => e.span().map(|span| super::rules::line_of(text, span.start)),
            _ => None,
        }
    }
}
