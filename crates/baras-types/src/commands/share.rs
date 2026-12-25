use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParselyUploadResponse {
    pub success: bool,
    pub link: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CardCopied {
    /// False when the save dialog was cancelled
    pub done: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SummaryKind {
    Group,
    Personal,
    /// `occurrence` picks one window
    Challenge {
        index: usize,
        occurrence: Option<usize>,
    },
    /// Of the player passed beside it
    Dummy,
}
