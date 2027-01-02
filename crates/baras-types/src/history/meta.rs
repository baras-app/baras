//! In `library.json`, never the regenerated history files, so a re-parse cannot clobber it

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParselyUpload {
    pub link: String,
    /// Local time
    pub uploaded_at: String,
    /// Whole-file uploads only; lets the UI offer "upload again" when the log grew
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_len: Option<u64>,
    #[serde(default)]
    pub visibility: u8,
}

/// Upload of one area visit, from its first fight's line to its last fight's
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AreaUpload {
    pub start_line: u64,
    pub end_line: u64,
    #[serde(flatten)]
    pub upload: ParselyUpload,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogMeta {
    #[serde(default)]
    pub favorite: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely: Option<ParselyUpload>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<AreaUpload>,
}

impl LogMeta {
    pub fn is_empty(&self) -> bool {
        !self.favorite
            && self.tags.is_empty()
            && self.note.is_empty()
            && self.parsely.is_none()
            && self.areas.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PullMeta {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<(f32, String)>,
    /// Left out of Boss Statistics unless "Show hidden" is on
    #[serde(default)]
    pub excluded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely: Option<ParselyUpload>,
}

impl PullMeta {
    pub fn is_empty(&self) -> bool {
        self.note.is_empty() && self.bookmarks.is_empty() && !self.excluded && self.parsely.is_none()
    }
}
