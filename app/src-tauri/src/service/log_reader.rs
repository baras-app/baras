//! Keeps what BARAS knows of the logs up to date: reads new ones and what was added to others in the background.

use baras_types::events;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use baras_core::library::{archive_reachable, archived_logs};
use baras_engine::log::LogEntry;
use baras_engine::shown;
use tauri::{AppHandle, Emitter};
use tracing::{debug, info};

use super::cleanup;
use crate::state::SharedState;

const SAVE_EVERY: usize = 25;

/// On a blocking thread: whole-log reads must not hold an async worker, least of all while a
/// cloud-only log downloads. One run at a time: a trigger during a run queues exactly one more pass.
pub(super) fn spawn(shared: Arc<SharedState>, app: AppHandle) {
    if shared.reading_logs.swap(true, Ordering::SeqCst) {
        shared.read_logs_again.store(true, Ordering::SeqCst);
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        loop {
            loop {
                let mut pass = Pass::new(&shared, &app);
                pass.read_folder();
                pass.read_archives();
                pass.finish();
                if !shared.read_logs_again.swap(false, Ordering::SeqCst) {
                    break;
                }
            }
            shared.reading_logs.store(false, Ordering::SeqCst);
            // A trigger that landed between the last check and the store
            // above found the flag still held; pick it up unless another
            // run already did
            if !shared.read_logs_again.swap(false, Ordering::SeqCst) || shared.reading_logs.swap(true, Ordering::SeqCst)
            {
                break;
            }
        }
    });
}

/// Reads what one log has new. Whether it has said by now whose it is
pub(super) async fn read_one(shared: &SharedState, path: &Path) -> bool {
    let Some(mut log) = shared.logs.read().await.folder.get(path).cloned() else {
        return false;
    };
    let read = tokio::task::spawn_blocking(move || {
        log.look();
        if log.needs_reading() && !log.is_in_cloud() {
            read(&mut log);
        }
        log
    });
    let Ok(log) = read.await else {
        return false;
    };
    let is_named = is_named(&log);
    shared.logs.write().await.folder.update(log);
    is_named
}

pub(super) fn is_named(log: &LogEntry) -> bool {
    log.contents.as_ref().is_some_and(|contents| contents.player.is_some())
}

fn read(log: &mut LogEntry) -> bool {
    log.read()
        .inspect_err(|e| debug!(path = %shown(&log.path), error = %e, "Failed to read log"))
        .is_ok()
}

struct Pass<'a> {
    shared: &'a SharedState,
    app: &'a AppHandle,
    read: usize,
    changed: bool,
}

/// No lock is held while a log is read, and only that log's entry is written back: what is archived, restored or
/// deleted meanwhile stays so.
impl<'a> Pass<'a> {
    fn new(shared: &'a SharedState, app: &'a AppHandle) -> Self {
        Self {
            shared,
            app,
            read: 0,
            changed: false,
        }
    }

    fn read_folder(&mut self) {
        let mut folder = self.shared.logs.blocking_read().folder.clone();
        folder.look_at_all();
        // One in iCloud is read once the player opens it, or the whole history would be downloaded
        for log in folder.unread().filter(|log| !log.is_in_cloud()) {
            let mut log = log.clone();
            let is_read = read(&mut log);
            self.shared.logs.blocking_write().folder.update(log);
            if is_read {
                self.count();
            }
        }
    }

    /// Only for the areas, so not when the history has them. Not while the archives are moving or out of reach either:
    /// what is known of them would be dropped
    fn read_archives(&mut self) {
        let (log_dir, is_moving) = {
            let config = self.shared.config.blocking_read();
            (PathBuf::from(&config.log_directory), config.archive_move_from.is_some())
        };
        let is_ready = self.shared.index_ready.load(Ordering::SeqCst);
        if !is_ready || is_moving || self.shared.archive_busy.load(Ordering::SeqCst) || !archive_reachable() {
            return;
        }
        let mut archives;
        {
            // Under the lock, or a log archived just now would be missing from the list
            let mut logs = self.shared.logs.blocking_write();
            archives = archived_logs();
            let known = logs.archived.len();
            logs.archived
                .retain(|name, _| archives.iter().any(|archive| archive.filename == *name));
            self.changed |= logs.archived.len() < known;
            archives.retain(|archive| {
                logs.archived_contents(archive).is_none() && !logs.unreadable_archives.contains(&archive.filename)
            });
        }
        if archives.is_empty() {
            return;
        }
        {
            let pulls = cleanup::pull_index(self.shared, &log_dir);
            archives.retain(|archive| {
                pulls
                    .facts_for(&archive.filename)
                    .is_none_or(|facts| facts.areas.is_empty())
            });
        }
        for archive in archives {
            let contents = archive.contents();
            let mut logs = self.shared.logs.blocking_write();
            match contents {
                Ok(contents) => {
                    logs.archived.insert(archive.filename, contents);
                    drop(logs);
                    self.count();
                }
                Err(e) => {
                    debug!(path = %shown(&archive.path), error = %e, "Failed to read archive");
                    logs.unreadable_archives.insert(archive.filename);
                }
            }
        }
    }

    /// Shows the first one at once, which is the log being played. The others now and then: a restart goes on from there
    fn count(&mut self) {
        self.read += 1;
        self.changed = true;
        if self.read == 1 || self.read.is_multiple_of(SAVE_EVERY) {
            self.save();
        }
    }

    fn save(&mut self) {
        self.shared.save_logs(&self.shared.logs.blocking_read());
        let _ = self.app.emit(events::LOG_FILES_CHANGED, ());
        self.changed = false;
    }

    fn finish(mut self) {
        if self.changed {
            self.save();
            info!(read = self.read, "Log index up to date");
        }
    }
}
