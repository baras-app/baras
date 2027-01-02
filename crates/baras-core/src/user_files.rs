//! Files that hold what the player entered. One that cannot be read is not written again while the app runs: what is in
//! memory is then a default, and saving it would erase the file

use baras_engine::shown;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Why a file is left alone
enum Reason {
    Unreadable(String),
    Newer(u32),
}

static UNREADABLE: Mutex<BTreeMap<PathBuf, Reason>> = Mutex::new(BTreeMap::new());

fn unreadable_files() -> MutexGuard<'static, BTreeMap<PathBuf, Reason>> {
    UNREADABLE.lock().unwrap_or_else(|p| p.into_inner())
}

fn is_gone(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false))
}

/// None without the file, or when it cannot be read
pub(crate) fn read<T>(path: &Path, parse: impl FnOnce(&[u8]) -> Result<T, String>) -> Option<T> {
    let parsed = match std::fs::read(path) {
        Ok(bytes) => parse(&bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => Err(e.to_string()),
    };
    parsed.map_err(|e| mark_unreadable(path, e)).ok()
}

pub(crate) fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    read(path, |bytes| {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        toml::from_str(text).map_err(|e| e.to_string())
    })
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    read(path, |bytes| serde_json::from_slice(bytes).map_err(|e| e.to_string()))
}

pub(crate) fn mark_unreadable(path: &Path, reason: String) {
    tracing::error!(path = %shown(path), %reason, "Unreadable file, left as it is");
    unreadable_files().insert(path.to_path_buf(), Reason::Unreadable(reason));
}

/// Written by a newer BARAS: saving it here would drop what this version does not know
pub(crate) fn mark_newer(path: &Path, version: u32) {
    tracing::warn!(path = %shown(path), version, "File of a newer BARAS, left as it is");
    unreadable_files().insert(path.to_path_buf(), Reason::Newer(version));
}

pub(crate) fn is_unreadable(path: &Path) -> bool {
    let mut files = unreadable_files();
    // Deleted by the player to start over
    if is_gone(path) {
        files.remove(path);
    }
    files.contains_key(path)
}

fn left_alone(path: &Path, reason: &Reason) -> String {
    let path = shown(path);
    match reason {
        Reason::Unreadable(_) => format!(
            "{path} could not be read, so BARAS leaves it as it is. Fix it and restart BARAS, or delete it to start over"
        ),
        Reason::Newer(_) => format!(
            "{path} was saved by a newer version of BARAS, so changes to it are not saved. Update BARAS to change it"
        ),
    }
}

/// Before every write of such a file
pub(crate) fn may_write(path: &Path) -> io::Result<()> {
    if !is_unreadable(path) {
        return Ok(());
    }
    match unreadable_files().get(path) {
        Some(reason) => Err(io::Error::other(left_alone(path, reason))),
        None => Ok(()),
    }
}

/// What to tell the player about each file, and the reason
pub fn unreadable() -> Vec<(String, String)> {
    let mut files = unreadable_files();
    files.retain(|path, _| !is_gone(path));
    files
        .iter()
        .map(|(path, reason)| {
            let detail = match reason {
                Reason::Unreadable(why) => why.clone(),
                Reason::Newer(version) => format!("version {version}"),
            };
            (left_alone(path, reason), detail)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_file_is_not_written_until_it_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("characters.json");
        assert!(read_json::<Vec<u8>>(&path).is_none());
        assert!(may_write(&path).is_ok(), "no file yet");

        std::fs::write(&path, "[1,").unwrap();
        assert!(read_json::<Vec<u8>>(&path).is_none());
        assert!(may_write(&path).is_err());
        assert!(unreadable().iter().any(|(told, _)| told.contains("characters.json")));
        // Fixed by hand, but the empty value is still what the app would save
        std::fs::write(&path, "[1, 2]").unwrap();
        assert!(may_write(&path).is_err());

        std::fs::remove_file(&path).unwrap();
        assert!(may_write(&path).is_ok());
        std::fs::write(&path, "[]").unwrap();
        assert!(may_write(&path).is_ok(), "written by the app itself");
    }
}
