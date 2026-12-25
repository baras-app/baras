use crate::shown;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// Empty when a definition did not come from a file
    pub file: PathBuf,
    pub line: Option<usize>,
    pub level: Level,
    pub code: &'static str,
    pub item: String,
    pub message: String,
}

impl Problem {
    pub(crate) fn of_file(path: &Path, level: Level, code: &'static str, message: String) -> Self {
        Self {
            file: path.to_path_buf(),
            line: None,
            level,
            code,
            item: "file".to_string(),
            message,
        }
    }

    pub(crate) fn log(&self) {
        tracing::warn!("{self}");
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.file.as_os_str().is_empty() {
            write!(f, "{}:", shown(&self.file))?;
            if let Some(line) = self.line {
                write!(f, "{line}:")?;
            }
            f.write_str(" ")?;
        }
        write!(f, "{}[{}] {}: {}", self.level, self.code, self.item, self.message)
    }
}
