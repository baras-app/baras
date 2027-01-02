//! Changing the archive folder: validate, switch, then move every archive
//! across. Cleanup and restores wait while it runs.

use baras_types::events;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use baras_core::library::{archive_path, default_archive_path, move_archives, set_archive_dir, validate_archive_dir};
use baras_engine::shown;
use baras_types::history::ArchiveMoveReport;
use tauri::{AppHandle, Emitter, Manager};

use super::ServiceHandle;
use crate::state::SharedState;

/// So a move and a cleanup never overlap; released on every exit path
pub(super) struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    pub(super) fn take(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            return Err("Archives are being moved or cleaned up; try again when that finishes".into());
        }
        Ok(Busy(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// `new` None = the default folder
pub async fn change_folder(
    shared: &Arc<SharedState>,
    app: &AppHandle,
    new: Option<String>,
) -> Result<ArchiveMoveReport, String> {
    if baras_core::paths::environment().is_some() {
        return Err("The archive folder can only be changed on Live".into());
    }
    let (log_dir, previous, pending) = {
        let config = shared.config.read().await;
        (
            PathBuf::from(&config.log_directory),
            config.archive_directory.clone(),
            config.archive_move_from.clone(),
        )
    };
    // A new move would overwrite the record of what the last one left behind
    if pending.is_some() {
        return Err("Archives from the last move are still in the old folder; use Retry first".into());
    }
    let from = archive_path();
    let to = new.as_deref().map_or_else(default_archive_path, PathBuf::from);
    let data_dir = baras_core::session_folders::data_dir().map_err(|e| e.to_string())?;
    validate_archive_dir(&to, &from, &log_dir, &data_dir)?;
    let _busy = Busy::take(&shared.archive_busy)?;

    // The new folder and the move's source are saved together: a quit or
    // crash mid-move resumes from `from` at the next startup
    set_archive_dir(new.as_deref().map(PathBuf::from));
    let handle = app.state::<ServiceHandle>();
    let move_from = from.to_string_lossy().into_owned();
    let saved = handle
        .set_config(|config| {
            config.archive_directory = new;
            config.archive_move_from = Some(move_from);
        })
        .await;
    if let Err(e) = saved {
        set_archive_dir(previous.as_deref().map(PathBuf::from));
        let _ = handle
            .set_config(|config| {
                config.archive_directory = previous;
                config.archive_move_from = None;
            })
            .await;
        return Err(e);
    }
    tracing::info!(from = %shown(&from), to = %shown(&to), "Moving archive folder");
    run_move(app, from, to).await
}

pub async fn retry(shared: &Arc<SharedState>, app: &AppHandle, from: String) -> Result<ArchiveMoveReport, String> {
    let _busy = Busy::take(&shared.archive_busy)?;
    // The first move created the folder; missing now means its drive is not
    // mounted, and recreating it would put archives on the wrong disk
    let to = archive_path();
    if !to.is_dir() {
        return Err(format!("The archive folder {} is not available", shown(&to)));
    }
    run_move(app, PathBuf::from(from), to).await
}

fn pending_after(report: &ArchiveMoveReport) -> Option<String> {
    (!report.failed.is_empty()).then(|| report.from.clone())
}

pub async fn resume(shared: &Arc<SharedState>, app: &AppHandle) {
    let Some(from) = shared.config.read().await.archive_move_from.clone() else {
        return;
    };
    tracing::info!(from = %shown(Path::new(&from)), "Resuming unfinished archive move");
    if let Err(e) = retry(shared, app, from).await {
        tracing::warn!(error = %e, "Could not resume archive move");
    }
}

async fn run_move(app: &AppHandle, from: PathBuf, to: PathBuf) -> Result<ArchiveMoveReport, String> {
    let report = tokio::task::spawn_blocking(move || move_archives(&from, &to))
        .await
        .map_err(|e| e.to_string())?;
    let pending = pending_after(&report);
    // The move is done either way: the report matters more than a failed save
    let saved = app
        .state::<ServiceHandle>()
        .set_config(|config| config.archive_move_from = pending)
        .await;
    if let Err(e) = saved {
        tracing::warn!(error = %e, "Failed to record archive move state");
    }
    let _ = app.emit(events::LOG_FILES_CHANGED, ());
    tracing::info!(
        moved = report.moved,
        skipped = report.skipped.len(),
        failed = report.failed.len(),
        "Archive move finished"
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(failed: &[&str]) -> ArchiveMoveReport {
        ArchiveMoveReport {
            from: "/old".into(),
            moved: 3,
            skipped: Vec::new(),
            failed: failed.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn complete_move_leaves_nothing_pending() {
        assert_eq!(pending_after(&report(&[])), None);
    }

    #[test]
    fn partial_move_stays_pending_from_source() {
        assert_eq!(pending_after(&report(&["a.txt.zst"])), Some("/old".to_string()));
    }

    #[test]
    fn busy_excludes_second_taker_until_dropped() {
        let flag = AtomicBool::new(false);
        let first = Busy::take(&flag).unwrap();
        assert!(Busy::take(&flag).is_err());
        drop(first);
        assert!(Busy::take(&flag).is_ok());
    }
}
