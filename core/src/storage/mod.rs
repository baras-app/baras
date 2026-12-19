//! Storage module for writing combat events to Parquet files.
//!
//! Each encounter is written to a separate parquet file with denormalized metadata.
//! Files are named `{encounter_idx:04}.parquet` (e.g., 0001.parquet, 0002.parquet).

pub mod error;
mod writer;

pub use error::StorageError;

pub use writer::{EncounterWriter, EventMetadata, EventRow, target_is_boss};

use std::path::{Path, PathBuf};

/// Get the data storage directory for parquet files.
/// Creates `~/.config/baras/data/` (or equivalent on Windows/Mac) if it doesn't exist.
pub fn data_dir() -> std::io::Result<PathBuf> {
    let base = crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("data");

    std::fs::create_dir_all(&base)?;
    Ok(base)
}

/// Get the encounters storage directory for a session.
/// Creates `~/.config/baras/data/{session_id}/` if it doesn't exist.
pub fn encounters_dir(session_id: &str) -> std::io::Result<PathBuf> {
    let base = data_dir()?.join(session_id);
    std::fs::create_dir_all(&base)?;
    Ok(base)
}

/// Directory for a comparison's pulls: `~/.config/baras/compare/`. Beside the
/// data dir, so a new live log clearing that dir never takes an open comparison.
pub fn compare_dir() -> std::io::Result<PathBuf> {
    let dir = crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("compare");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Clear the comparison's pulls. Called on app startup.
pub fn clear_compare_dir() -> std::io::Result<()> {
    clear_dir(&compare_dir()?)
}

/// Clear all data in the data directory.
/// Called on app startup and when switching log files.
pub fn clear_data_dir() -> std::io::Result<()> {
    clear_dir(&data_dir()?)
}

/// Remove everything inside `dir`, keeping `dir`. An entry that can't be
/// removed (on Windows, a parquet a query still has open) is logged and
/// skipped; only an unreadable `dir` is an error.
fn clear_dir(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let removed = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = removed {
            tracing::warn!(path = %path.display(), error = %e, "Could not clear parsed data");
        }
    }
    Ok(())
}

/// Generate parquet filename for an encounter.
pub fn encounter_filename(encounter_idx: u32) -> String {
    format!("{:04}.parquet", encounter_idx)
}

#[cfg(test)]
mod clear_tests {
    use super::*;

    fn fill(dir: &Path) {
        std::fs::write(dir.join("0001.parquet"), b"x").unwrap();
        std::fs::create_dir(dir.join("session")).unwrap();
        std::fs::write(dir.join("session/0002.parquet"), b"x").unwrap();
    }

    #[test]
    fn clear_dir_removes_files_and_subdirs_keeps_dir() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        clear_dir(dir.path()).unwrap();
        assert!(dir.path().is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn clear_dir_continues_past_failed_entry() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("m-locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("open.parquet"), b"x").unwrap();
        // Its file can't be unlinked: stands in for a parquet Windows holds open
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        for name in ["a.parquet", "z.parquet"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.path().join("b-session")).unwrap();
        let result = clear_dir(dir.path());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_ok());
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, vec!["m-locked".to_string()]);
    }
}
