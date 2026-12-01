//! Changing the archive folder: validate, switch, then move every archive
//! across and re-key the area cache. Cleanup and restores wait while it runs.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use baras_core::context::AppConfigExt;
use baras_core::library::{archive_path, default_archive_path, move_archives, set_archive_dir, validate_archive_dir};
use baras_types::history::ArchiveMoveReport;
use tauri::{AppHandle, Emitter};

use super::cleanup;
use crate::state::SharedState;

/// Holds `archive_busy` for one move; released on every exit path
struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    fn take(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            return Err("Archives are already being moved".into());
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
    let (log_dir, previous) = {
        let config = shared.config.read().await;
        (PathBuf::from(&config.log_directory), config.archive_directory.clone())
    };
    let from = archive_path();
    let to = new.as_deref().map_or_else(default_archive_path, PathBuf::from);
    let data_dir = baras_core::storage::data_dir().map_err(|e| e.to_string())?;
    validate_archive_dir(&to, &from, &log_dir, &data_dir)?;
    let _busy = Busy::take(&shared.archive_busy)?;

    set_archive_dir(new.as_deref().map(PathBuf::from));
    let saved = {
        let mut config = shared.config.write().await;
        config.archive_directory = new;
        config.clone().save()
    };
    if let Err(e) = saved {
        set_archive_dir(previous.as_deref().map(PathBuf::from));
        shared.config.write().await.archive_directory = previous;
        return Err(format!("Couldn't save the archive folder: {e}"));
    }
    tracing::info!(from = %from.display(), to = %to.display(), "Moving archive folder");
    run_move(shared, app, from, to).await
}

/// Move what a previous move left behind in `from` into the current folder
pub async fn retry(shared: &Arc<SharedState>, app: &AppHandle, from: String) -> Result<ArchiveMoveReport, String> {
    let _busy = Busy::take(&shared.archive_busy)?;
    run_move(shared, app, PathBuf::from(from), archive_path()).await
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
        let live = cleanup::live_path(shared).await;
        cleanup::with_library(shared, live.as_deref(), |lib| lib.areas.rekey(&moved)).await;
        let directory = shared.directory_index.read().await;
        let areas = shared.area_cache.read().await;
        cleanup::save_log_caches(app, &directory, &areas);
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
