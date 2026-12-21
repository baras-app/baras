//! Changing the archive folder: validate, switch, then move every archive
//! across and re-key the area cache. Cleanup and restores wait while it runs.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use baras_core::context::LogAreaCache;
use baras_core::library::{archive_path, default_archive_path, move_archives, set_archive_dir, validate_archive_dir};
use baras_types::history::ArchiveMoveReport;
use tauri::{AppHandle, Emitter, Manager};

use super::{ServiceHandle, cleanup};
use crate::state::SharedState;

/// Holds `archive_busy` for one archive move or cleanup run, so the two
/// never overlap; released on every exit path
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

/// Point the archive at `new` (None = the default folder) and move every
/// archive there.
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
    let data_dir = baras_core::storage::data_dir().map_err(|e| e.to_string())?;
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
    tracing::info!(from = %from.display(), to = %to.display(), "Moving archive folder");
    run_move(shared, app, from, to).await
}

/// Move what a previous move left behind in `from` into the current folder
pub async fn retry(shared: &Arc<SharedState>, app: &AppHandle, from: String) -> Result<ArchiveMoveReport, String> {
    let _busy = Busy::take(&shared.archive_busy)?;
    // The first move created the folder; missing now means its drive is not
    // mounted, and recreating it would put archives on the wrong disk
    let to = archive_path();
    if !to.is_dir() {
        return Err(format!("The archive folder {} is not available", to.display()));
    }
    run_move(shared, app, PathBuf::from(from), to).await
}

/// The folder still holding archives after a move, if any failed
fn pending_after(report: &ArchiveMoveReport) -> Option<String> {
    (!report.failed.is_empty()).then(|| report.from.clone())
}

/// Finish a move a quit or crash cut short, from the folder it recorded
pub async fn resume(shared: &Arc<SharedState>, app: &AppHandle) {
    let Some(from) = shared.config.read().await.archive_move_from.clone() else {
        return;
    };
    tracing::info!(from = %from, "Resuming unfinished archive move");
    if let Err(e) = retry(shared, app, from).await {
        tracing::warn!(error = %e, "Could not resume archive move");
    }
}

async fn run_move(
    shared: &Arc<SharedState>,
    app: &AppHandle,
    from: PathBuf,
    to: PathBuf,
) -> Result<ArchiveMoveReport, String> {
    let (moved, report) = tokio::task::spawn_blocking(move || move_archives(&from, &to))
        .await
        .map_err(|e| e.to_string())?;
    if !moved.is_empty() {
        // The area indexer may not have loaded the cache yet: rekey the saved
        // entries rather than an empty cache
        {
            let mut areas = shared.area_cache.write().await;
            if areas.is_empty()
                && let Some(path) = baras_core::context::default_cache_path()
            {
                *areas = LogAreaCache::load_from_disk(&path);
            }
        }
        let live = cleanup::live_path(shared).await;
        cleanup::with_library(shared, live.as_deref(), |lib| lib.areas.rekey(&moved)).await;
        let directory = shared.directory_index.read().await;
        let areas = shared.area_cache.read().await;
        // Before the full index is built the directory cache holds only the
        // newest log, so only the areas are saved then
        if shared.index_ready.load(Ordering::SeqCst) {
            cleanup::save_log_caches(app, &directory, &areas);
        } else if let Some(path) = baras_core::context::default_cache_path()
            && let Err(e) = areas.save_to_disk(&path)
        {
            tracing::warn!(error = %e, "Failed to save area cache");
        }
    }
    let pending = pending_after(&report);
    // The move is done either way: the report matters more than a failed save
    let saved = app
        .state::<ServiceHandle>()
        .set_config(|config| config.archive_move_from = pending)
        .await;
    if let Err(e) = saved {
        tracing::warn!(error = %e, "Failed to record archive move state");
    }
    let _ = app.emit("log-files-changed", ());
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
