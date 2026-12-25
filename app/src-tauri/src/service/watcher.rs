use super::{CombatService, OverlayUpdate, ServiceCommand, cleanup, directory, history, log_reader, process_monitor};
use baras_core::log_folder::KnownLogs;
use baras_core::log_folder::watcher::{DirectoryWatcher, diff_listing};
use baras_engine::log::LogIndex;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::Emitter;
use tracing::{debug, error, info, warn};

/// Newest, and neither tailed nor pending.
fn needs_rotation_check(path: &Path, newest: Option<&Path>, active: Option<&Path>, pending: Option<&Path>) -> bool {
    newest == Some(path) && active != Some(path) && pending != Some(path)
}

/// Listing names is cheap and reads no file, so cloud-only logs stay in the cloud.
pub(super) const LOG_RESCAN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

impl CombatService {
    /// Catches logs the watcher missed: a dropped event, a sync client that renamed a file in, a
    /// network drive that never notifies. A failed listing changes nothing.
    pub(super) async fn rescan_log_dir(&mut self) {
        let ready = self.shared.index_ready.load(Ordering::SeqCst);
        if !ready {
            return;
        }
        let dir = PathBuf::from(&self.shared.config.read().await.log_directory);
        let listing = tokio::task::spawn_blocking(move || {
            std::fs::read_dir(&dir).and_then(|read| read.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>())
        })
        .await;
        let listing = match listing {
            Ok(Ok(listing)) => listing,
            Ok(Err(e)) => {
                debug!(error = %e, "Log folder rescan skipped: listing failed");
                return;
            }
            Err(_) => return,
        };
        let (new, gone) = diff_listing(&self.shared.logs.read().await.folder, &listing, ready);
        // New first, so a log seen under another path form is switched to
        // before anything is dropped
        for path in new {
            info!(path = %path.display(), "Rescan: found log the watcher missed");
            self.file_detected(path).await;
        }
        // Only what is really gone: a path that still exists is the same
        // file under another form, never a deletion
        for path in gone.into_iter().filter(|p| !p.exists()) {
            info!(path = %path.display(), "Rescan: log no longer in folder");
            self.file_removed(path).await;
        }
    }

    pub(super) async fn on_directory_changed(&mut self) {
        if let Some(handle) = self.directory_handle.take() {
            self.shared.watching.store(false, Ordering::SeqCst);
            handle.abort();
            let _ = handle.await;
        }

        self.stop_tailing().await;
        self.shared.index_ready.store(false, Ordering::SeqCst);

        self.shared.is_live_tailing.store(true, Ordering::SeqCst);
        self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);

        self.start_watcher().await;
    }
    pub(super) async fn file_detected(&mut self, path: PathBuf) {
        // Reported again (watcher and rescan both saw it, or a sync client re-announced it): nothing new,
        // unless an index refresh listed the new log before its event came and the switch is still due
        let (added, newest) = {
            let mut logs = self.shared.logs.write().await;
            let added = logs.folder.add(&path);
            (added, logs.folder.newest().map(|log| log.path.clone()))
        };
        if !added {
            let active = cleanup::live_path(&self.shared).await;
            if !needs_rotation_check(
                &path,
                newest.as_deref(),
                active.as_deref(),
                self.pending_file.as_deref(),
            ) {
                return;
            }
        }

        // The previous "newest" file is now complete and should be read to its end
        log_reader::spawn(self.shared.clone(), self.app_handle.clone());

        let _ = self.app_handle.emit("log-files-changed", ());

        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }

        let (is_newest, is_empty) = {
            let logs = self.shared.logs.read().await;
            match logs.folder.newest() {
                Some(log) if log.path == path => (true, log.is_empty()),
                _ => (false, false),
            }
        };

        if !is_newest {
            return;
        }

        let has_player = self
            .shared
            .read_session(|session| session.player_confirmed())
            .await
            .unwrap_or(false);

        // Preserves the current session for viewing/uploading until new data arrives
        if is_empty && has_player {
            info!(
                new_file = %path.display(),
                "Empty log file detected, deferring switch until content arrives"
            );
            self.pending_file = Some(path);
            // Windows coalesces Create+Modify, so the OS may not deliver a separate Modify
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            interval.tick().await;
            self.pending_file_interval = Some(interval);
            // The old character logged out: drop its "show when absent" placeholders
            self.shared
                .with_session(|session| session.clear_uptime_tracking())
                .await;
            let _ = self.app_handle.emit("session-ended", ());
            self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
            return;
        }

        info!(
            new_file = %path.display(),
            "Log file rotation detected, switching to new file"
        );
        self.pending_file = None;
        self.pending_file_interval = None;
        self.start_tailing(path).await;
    }

    pub(super) async fn file_modified(&mut self, path: PathBuf) {
        let is_unnamed = {
            let logs = self.shared.logs.read().await;
            logs.folder.get(&path).is_some_and(|log| !log_reader::is_named(log))
        };
        if is_unnamed && log_reader::read_one(&self.shared, &path).await {
            debug!(path = %path.display(), "Read character name from modified file");
            let _ = self.app_handle.emit("log-files-changed", ());
        }

        if self.pending_file.as_ref() == Some(&path) {
            self.check_pending_file().await;
        }
    }

    /// Also polled as a fallback when the OS coalesces Create+Modify events.
    pub(super) async fn check_pending_file(&mut self) {
        let path = match self.pending_file.clone() {
            Some(p) => p,
            None => {
                self.pending_file_interval = None;
                return;
            }
        };

        let has_content = {
            let mut logs = self.shared.logs.write().await;
            logs.folder.look_at(&path);
            logs.folder
                .newest()
                .is_some_and(|log| log.path == path && !log.is_empty())
        };

        if has_content {
            info!(
                file = %path.display(),
                "Pending file now has content, switching"
            );
            self.pending_file = None;
            self.pending_file_interval = None;
            self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
            self.start_tailing(path).await;
        }
    }

    pub(super) async fn file_removed(&mut self, path: PathBuf) {
        let was_active = cleanup::live_path(&self.shared).await.as_ref() == Some(&path);
        {
            let mut logs = self.shared.logs.write().await;
            logs.folder.remove(&path);
        }

        let _ = self.app_handle.emit("log-files-changed", ());

        if was_active {
            self.stop_tailing().await;
            let next = {
                let logs = self.shared.logs.read().await;
                logs.folder.newest().map(|log| log.path.clone())
            };
            if let Some(next_path) = next {
                self.start_tailing(next_path).await;
            }
        }
    }

    pub(super) async fn log_replaced(&mut self, path: PathBuf) {
        if cleanup::live_path(&self.shared).await.as_ref() == Some(&path) {
            self.start_tailing(path).await;
        }
    }

    pub(super) async fn start_watcher(&mut self) {
        let dir = {
            let config = self.shared.config.read().await;
            PathBuf::from(&config.log_directory)
        };

        if !dir.exists() {
            warn!(directory = %dir.display(), "Log directory does not exist");
            // The game creates the folder once combat logging is turned on:
            // start watching as soon as it appears instead of needing a restart
            let cmd_tx = self.cmd_tx.clone();
            self.directory_handle = Some(tokio::spawn(async move {
                while !dir.exists() {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
                let _ = cmd_tx.send(ServiceCommand::DirectoryChanged);
            }));
            return;
        }
        if !dir.is_dir() {
            warn!(directory = %dir.display(), "Log directory path is not a directory");
            return;
        }

        match LogIndex::newest_in(&dir) {
            Ok(index) => {
                let newest = index.newest().map(|log| log.path.clone());
                self.shared.logs.write().await.folder = index;
                let _ = self.app_handle.emit("log-files-changed", ());

                if let Some(newest) = newest {
                    self.start_tailing(newest).await;
                }
            }
            Err(e) => {
                error!(directory = %dir.display(), error = %e, "Failed to find the newest log");
                let _ = self
                    .app_handle
                    .emit("directory-error", format!("Failed to find the newest log: {e}"));
            }
        }

        // What is remembered avoids opening thousands of files on every startup
        let backfill_dir = dir.clone();
        let backfill_shared = self.shared.clone();
        let backfill_app_handle = self.app_handle.clone();
        tokio::task::spawn_blocking(move || {
            let mut remembered = KnownLogs::load();
            match LogIndex::list(&backfill_dir, std::mem::take(&mut remembered.folder)) {
                Ok(full_index) => {
                    remembered.folder = full_index;
                    let shared = backfill_shared;
                    let app_handle = backfill_app_handle;
                    // Blocking write into the async RwLock: we're on a spawn_blocking thread
                    let rt = tokio::runtime::Handle::current();
                    let is_current = rt.block_on(async {
                        // Another folder may have been chosen while this one was listed
                        let is_current = Path::new(&shared.config.read().await.log_directory) == backfill_dir;
                        if is_current {
                            shared.logs.write().await.absorb(remembered);
                        }
                        is_current
                    });
                    if !is_current {
                        return;
                    }
                    shared.index_ready.store(true, Ordering::SeqCst);
                    log_reader::spawn(shared.clone(), app_handle.clone());
                    let _ = app_handle.emit("log-files-changed", ());
                    info!("Background index backfill complete");
                    baras_core::library::sweep_partial(&backfill_dir);
                    // A move cut short by a quit or crash finishes after the
                    // sweep (which would delete its temp copies) and before cleanup
                    rt.block_on(super::archive_move::resume(&shared, &app_handle));
                    rt.block_on(cleanup::run(&shared, &app_handle));
                }
                Err(e) => {
                    error!(error = %e, "Background index backfill failed");
                }
            }
        });

        let mut watcher = match DirectoryWatcher::new(&dir) {
            Ok(w) => w,
            Err(e) => {
                error!(directory = %dir.display(), error = %e, "Failed to create directory watcher");
                self.shared.watching.store(false, Ordering::SeqCst);
                return;
            }
        };

        let cmd_tx = self.cmd_tx.clone();
        let shared = self.shared.clone();

        let handle = tokio::spawn(async move {
            while let Some(event) = watcher.next_event().await {
                if let Some(cmd) = directory::translate_event(event)
                    && cmd_tx.send(cmd).is_err()
                {
                    break;
                }
            }
            shared.watching.store(false, Ordering::SeqCst);
        });

        self.directory_handle = Some(handle);
        self.shared.watching.store(true, Ordering::SeqCst);
        let _ = self
            .app_handle
            .emit("session-updated", super::SessionEvent::WatcherStarted);
    }
}

impl CombatService {
    pub(super) async fn stop_tailing(&mut self) {
        if self.tail_handle.is_some() {
            debug!("Stopping active tail task");
        }

        self.shared.in_combat.store(false, Ordering::SeqCst);

        self.stop_process_monitor();

        if let Some(handle) = self.effects_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        if let Some(handle) = self.metrics_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        if let Some(handle) = self.tail_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        // The log loop is gone, so it ends once every fight is written: a late one must not land in the emptied folder
        if let Some(handle) = self.writer_handle.take()
            && tokio::time::timeout(std::time::Duration::from_secs(5), handle)
                .await
                .is_err()
        {
            warn!("Fights are still being written, going on without them");
        }

        let ended = self.shared.session.write().await.take();
        if let Some(session) = &ended {
            let path = session.read().await.path().to_path_buf();
            self.shared.logs.write().await.folder.look_at(&path);
        }
        if let Some(session) = ended
            && self.shared.is_live_tailing.load(Ordering::SeqCst)
        {
            history::persist_final(&session).await;
        }
    }

    /// Reconciles the auto-hide on transitions. Stopped by `stop_tailing`; a no-op while one runs.
    pub(super) fn start_process_monitor(&mut self) {
        if self.process_monitor_handle.is_some() {
            return;
        }

        let overlay_tx = self.overlay_tx.clone();
        let shared = self.shared.clone();
        let handle = tokio::spawn(async move {
            let mut was_running = shared.game_running.load(Ordering::SeqCst);

            loop {
                match process_monitor::is_game_running().await {
                    Some(is_running) => {
                        shared.game_running.store(is_running, Ordering::SeqCst);

                        if was_running && !is_running {
                            info!("Game process no longer detected");
                            shared.with_session(|session| session.clear_uptime_tracking()).await;
                        } else if !was_running && is_running {
                            // Stale-recovery stays blocked until a fresh session confirms a new character.
                            info!("Game process detected; waiting for fresh log session before restoring overlays");
                            shared.auto_hide.set_game_starting(true);
                        }
                        if was_running != is_running {
                            overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
                        }

                        was_running = is_running;
                    }
                    None => {
                        // Check failed: assume running, keep state, retry next poll
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
            }
        });

        self.process_monitor_handle = Some(handle);
    }

    fn stop_process_monitor(&mut self) {
        if let Some(handle) = self.process_monitor_handle.take() {
            handle.abort();
        }
    }

    pub(super) async fn refresh_index(&mut self) {
        let log_dir = self.shared.config.read().await.log_directory.clone();
        let is_ready = self.shared.index_ready.load(Ordering::SeqCst);
        let known = self.shared.logs.read().await.folder.clone();
        let listed = tokio::task::spawn_blocking(move || {
            let known = if is_ready { known } else { KnownLogs::load().folder };
            LogIndex::list(Path::new(&log_dir), known)
        })
        .await;
        match listed {
            Ok(Ok(index)) => {
                self.shared.logs.write().await.folder = index;
                log_reader::spawn(self.shared.clone(), self.app_handle.clone());
            }
            Ok(Err(e)) => warn!(error = %e, "Log folder not listed"),
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "/logs/combat_2026-11-01_10_00_00_000001.txt";
    const NEW: &str = "/logs/combat_2026-11-01_11_00_00_000001.txt";

    fn p(s: &str) -> Option<&Path> {
        Some(Path::new(s))
    }

    #[test]
    fn known_newest_log_not_tailed_still_switches() {
        assert!(needs_rotation_check(Path::new(NEW), p(NEW), p(OLD), None));
    }

    #[test]
    fn known_log_already_tailed_is_ignored() {
        assert!(!needs_rotation_check(Path::new(NEW), p(NEW), p(NEW), None));
    }

    #[test]
    fn known_log_already_pending_is_ignored() {
        assert!(!needs_rotation_check(Path::new(NEW), p(NEW), p(OLD), p(NEW)));
    }

    #[test]
    fn known_older_log_is_ignored() {
        assert!(!needs_rotation_check(Path::new(OLD), p(NEW), p(NEW), None));
    }
}
