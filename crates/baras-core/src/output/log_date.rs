use std::path::Path;

use chrono::NaiveDateTime;

pub use crate::log::{LogDate, LogError as LogDateError};

/// When the log was started, by `LogDate::find`. Only a day without a time reads the file.
pub fn log_started_at(path: &Path, given: Option<LogDate>) -> Result<NaiveDateTime, LogDateError> {
    let name = path.file_name().map(|name| name.to_string_lossy());
    match LogDate::find(given, name.as_deref())? {
        LogDate::Started(at) => Ok(at),
        day => day
            .started_at(&crate::log::map(path)?)
            .ok_or_else(|| LogDateError::NotALog(path.to_path_buf())),
    }
}
