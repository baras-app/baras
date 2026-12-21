//! Log directory, library and cleanup

use std::path::PathBuf;

use baras_core::history::LibraryMeta;
use baras_types::history::{ArchiveMoveReport, CleanupPlan, CleanupReport, ContentTag, LibraryRow, LogStatus};

use crate::service::{AreaVisitInfo, LogFileInfo, ServiceCommand, cleanup};
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Directory Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Send command to refresh the directory index
    pub async fn refresh_index(&self) -> Result<(), String> {
        self.send(ServiceCommand::RefreshIndex).await
    }

    /// Send command to restart the directory watcher
    pub async fn restart_watcher(&self) -> Result<(), String> {
        self.send(ServiceCommand::DirectoryChanged).await
    }

    /// Get log file entries for the UI
    pub async fn log_files(&self) -> Vec<LogFileInfo> {
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let catalog = self.area_catalog();
        let index = self.shared.directory_index.read().await;
        let area_cache = self.shared.area_cache.read().await;
        let shared = self.shared.clone();
        tokio::task::block_in_place(|| {
            let pulls = cleanup::pull_index(&shared, &log_dir);
            let meta = shared.library_meta.locked();

            index
                .entries()
                .into_iter()
                .map(|e| {
                    let facts = pulls.facts_for(&e.filename);
                    let areas = baras_core::library::log_areas(area_cache.get(&e.path), facts, &catalog).map(|areas| {
                        areas
                            .iter()
                            .map(|a| AreaVisitInfo {
                                display: a.display_name(),
                                area_name: a.area_name.clone(),
                                difficulty: a.difficulty_name.clone(),
                                difficulty_tier: a.difficulty_tier().map(str::to_string),
                            })
                            .collect()
                    });

                    LogFileInfo {
                        link: facts.map(|f| f.link()).unwrap_or_default(),
                        path: e.path.to_string_lossy().into_owned(),
                        display_name: e.display_name(),
                        character_name: e.character_name.clone(),
                        date: e.formatted_datetime(),
                        day_of_week: e.day_of_week(),
                        is_empty: e.is_empty,
                        file_size: e.file_size,
                        areas,
                        parsely: meta
                            .log(&e.filename)
                            .and_then(|m| m.parsely.as_ref().map(|p| p.link.clone())),
                    }
                })
                .collect()
        })
    }

    /// Get total size of all log files in bytes
    pub async fn log_directory_size(&self) -> u64 {
        let index = self.shared.directory_index.read().await;
        index.total_size()
    }

    /// Get count of log files
    pub async fn log_file_count(&self) -> usize {
        let index = self.shared.directory_index.read().await;
        index.len()
    }

    /// Dry run of the saved cleanup rules. Nothing is touched.
    pub async fn preview_log_cleanup(&self) -> CleanupPlan {
        let live = cleanup::live_path(&self.shared).await;
        cleanup::plan(&self.shared, &self.app_handle, live.as_deref()).await
    }

    /// Archive and delete whatever the saved rules select right now.
    pub async fn run_log_cleanup(&self) -> CleanupReport {
        cleanup::run(&self.shared, &self.app_handle).await
    }

    pub async fn retained_content(&self) -> Vec<ContentTag> {
        self.shared.library_meta.locked().retain.clone()
    }

    /// Apply one edit to `library.json` and save it; false when the save failed
    pub(super) fn edit_library_meta(&self, edit: impl FnOnce(&mut LibraryMeta)) -> bool {
        let mut meta = self.shared.library_meta.locked();
        edit(&mut meta);
        meta.save()
            .inspect_err(|e| tracing::warn!(error = %e, "Failed to save library.json"))
            .is_ok()
    }

    pub async fn set_retained_content(&self, retain: Vec<ContentTag>) -> bool {
        self.edit_library_meta(|m| m.retain = retain)
    }

    /// Every log in the directory with its history and metadata joined.
    pub async fn library(&self) -> Vec<LibraryRow> {
        let open = self.active_file_path().await;
        let tailing = self.shared.is_live_tailing.load(std::sync::atomic::Ordering::SeqCst);
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let shared = self.shared.clone();
        let catalog = self.area_catalog();
        let directory = self.shared.directory_index.read().await;
        let areas = self.shared.area_cache.read().await;
        tokio::task::block_in_place(|| {
            let pulls = cleanup::pull_index(&shared, &log_dir);
            let meta = shared.library_meta.locked();
            let patch = |at: chrono::NaiveDateTime| {
                baras_core::game_data::game_version_at(&at.format("%Y-%m-%dT%H:%M").to_string()).to_string()
            };
            let mut rows_out: Vec<LibraryRow> = directory
                .entries()
                .into_iter()
                .map(|e| {
                    let info = pulls.log_info(&e.filename);
                    let rows = info.map_or(&[][..], |(r, _)| r);
                    let is_open = open.as_deref() == Some(e.path.as_path());
                    let status = if is_open && tailing {
                        LogStatus::Live
                    } else {
                        match info {
                            Some((_, true)) => LogStatus::Stale,
                            Some((_, false)) => LogStatus::Indexed,
                            None => LogStatus::NoHistory,
                        }
                    };
                    let log_meta = meta.log(&e.filename);
                    let facts = pulls.facts_for(&e.filename);
                    let log_areas =
                        baras_core::library::log_areas(areas.get(&e.path), facts, &catalog).unwrap_or_default();
                    LibraryRow {
                        link: facts.map(|f| f.link()).unwrap_or_default(),
                        content: baras_core::library::content_tags(&log_areas, rows),
                        path: e.path.to_string_lossy().into_owned(),
                        filename: e.filename.clone(),
                        game_version: patch(e.created_at),
                        date: e.formatted_datetime(),
                        character: e.character_name.clone(),
                        server: rows.first().map(|r| r.server.clone()).unwrap_or_default(),
                        size: e.file_size,
                        original_size: None,
                        areas: log_areas.iter().map(|x| x.display_name()).collect(),
                        pulls: rows.len() as u32,
                        kills: rows.iter().filter(|r| r.success).count() as u32,
                        dummy_only: !rows.is_empty()
                            && rows
                                .iter()
                                .all(|r| !r.is_operation && r.operation == baras_core::history::DUMMY_GROUP),
                        status,
                        open: is_open,
                        favorite: log_meta.is_some_and(|m| m.favorite),
                        tags: log_meta.map(|m| m.tags.clone()).unwrap_or_default(),
                        run_tags: meta.run_tags_for_log(&e.filename),
                        note: log_meta.map(|m| m.note.clone()).unwrap_or_default(),
                        parsely: log_meta.and_then(|m| m.parsely.as_ref().map(|p| p.link.clone())),
                        parsely_fights: meta.pull_parsely_count(&e.filename),
                    }
                })
                .collect();
            // Archived logs are no longer in the directory; the areas moved with them.
            // A log both on disk and archived (interrupted archive, manual copy) lists once, as the on-disk file
            let on_disk: std::collections::HashSet<String> = rows_out.iter().map(|r| r.filename.clone()).collect();
            for a in baras_core::library::archived_logs()
                .into_iter()
                .filter(|a| !on_disk.contains(&a.filename))
            {
                let info = pulls.log_info(&a.filename);
                let rows = info.map_or(&[][..], |(r, _)| r);
                let status = if info.is_some_and(|(_, stale)| stale) {
                    LogStatus::ArchivedStale
                } else {
                    LogStatus::Archived
                };
                let log_meta = meta.log(&a.filename);
                let facts = pulls.facts_for(&a.filename);
                let log_areas = baras_core::library::log_areas(areas.get(&a.path), facts, &catalog).unwrap_or_default();
                let created = baras_core::context::parse_log_filename(&a.filename).map(|(_, dt)| dt);
                rows_out.push(LibraryRow {
                    link: facts.map(|f| f.link()).unwrap_or_default(),
                    content: baras_core::library::content_tags(&log_areas, rows),
                    path: a.path.to_string_lossy().into_owned(),
                    game_version: created.map(patch).unwrap_or_default(),
                    date: created
                        .map(|dt| dt.format("%Y-%m-%d %-H:%M").to_string())
                        .unwrap_or_default(),
                    character: rows.first().map(|r| r.character.clone()),
                    server: rows.first().map(|r| r.server.clone()).unwrap_or_default(),
                    size: a.compressed_size,
                    original_size: a.original_size,
                    areas: log_areas.iter().map(|x| x.display_name()).collect(),
                    pulls: rows.len() as u32,
                    kills: rows.iter().filter(|r| r.success).count() as u32,
                    dummy_only: !rows.is_empty()
                        && rows
                            .iter()
                            .all(|r| !r.is_operation && r.operation == baras_core::history::DUMMY_GROUP),
                    status,
                    open: false,
                    favorite: log_meta.is_some_and(|m| m.favorite),
                    tags: log_meta.map(|m| m.tags.clone()).unwrap_or_default(),
                    run_tags: meta.run_tags_for_log(&a.filename),
                    note: log_meta.map(|m| m.note.clone()).unwrap_or_default(),
                    parsely: log_meta.and_then(|m| m.parsely.as_ref().map(|p| p.link.clone())),
                    parsely_fights: meta.pull_parsely_count(&a.filename),
                    filename: a.filename,
                });
            }
            // The open log first, then newest first; the filename carries the
            // timestamp in sortable form for raw and archived logs alike
            rows_out.sort_by(|a, b| b.open.cmp(&a.open).then_with(|| b.filename.cmp(&a.filename)));
            rows_out
        })
    }

    pub async fn set_log_favorite(&self, filename: String, favorite: bool) -> bool {
        self.edit_library_meta(|m| m.set_favorite(&filename, favorite))
    }

    /// The user's tags and note on one log.
    pub fn set_log_meta(&self, filename: &str, tags: Vec<String>, note: &str) -> bool {
        self.edit_library_meta(|m| m.set_log_meta(filename, tags, note))
    }

    /// Hide or show one pull in Boss Statistics
    pub fn set_pull_hidden(&self, filename: &str, start_ms: i64, hidden: bool) -> bool {
        self.edit_library_meta(|m| m.set_pull_hidden(filename, start_ms, hidden))
    }

    /// Remove a tag from every run of one log (the gray run tags in Log Management)
    pub fn remove_run_tag_for_log(&self, filename: &str, tag: &str) -> bool {
        self.edit_library_meta(|m| m.remove_run_tag_for_log(filename, tag))
    }

    /// Decompress an archived log back into the log directory.
    pub async fn restore_log(&self, filename: String) -> Result<PathBuf, String> {
        // Held for the whole restore, so a move or cleanup can't start mid-way
        let _busy = crate::service::archive_move::Busy::take(&self.shared.archive_busy)?;
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let mut directory = self.shared.directory_index.write().await;
        let mut areas = self.shared.area_cache.write().await;
        let restored = {
            let mut meta = self.shared.library_meta.locked();
            let mut lib = baras_core::library::LibraryMut {
                directory: &mut directory,
                areas: &mut areas,
                meta: &mut meta,
                live: None,
            };
            baras_core::library::restore(&mut lib, &log_dir, &filename).map_err(|e| e.to_string())?
        };
        cleanup::save_log_caches(&self.app_handle, &directory, &areas);
        Ok(restored)
    }

    /// Delete one log (or archive) with everything it owns: history, notes,
    /// tags, Parsely links, caches. A favorite is unmarked first since the
    /// user asked for exactly this file; the live log is refused.
    /// Delete logs (raw or archived) with everything they own, favorites
    /// included: a deliberate delete outranks the favorite guard.
    pub async fn delete_logs(&self, paths: Vec<PathBuf>) -> baras_types::history::DeleteReport {
        // An archive deleted while a move copies it would reappear in the new folder
        let Ok(_busy) = crate::service::archive_move::Busy::take(&self.shared.archive_busy) else {
            return baras_types::history::DeleteReport {
                failed: paths.iter().map(|p| p.display().to_string()).collect(),
                ..Default::default()
            };
        };
        let live = self.active_file_path().await;
        let report = cleanup::with_library(&self.shared, live.as_deref(), |lib| {
            for name in paths.iter().filter_map(|p| p.file_name().and_then(|f| f.to_str())) {
                lib.meta.set_favorite(name.strip_suffix(".zst").unwrap_or(name), false);
            }
            let report = baras_core::library::delete(lib, &paths, false);
            if let Err(e) = lib.meta.save() {
                tracing::warn!(error = %e, "Failed to save library.json");
            }
            report
        })
        .await;
        let directory = self.shared.directory_index.read().await;
        let areas = self.shared.area_cache.read().await;
        cleanup::save_log_caches(&self.app_handle, &directory, &areas);
        report
    }

    /// Compress logs into the archive, with progress on the cleanup event.
    pub async fn archive_logs(&self, paths: Vec<PathBuf>) -> baras_types::history::CleanupReport {
        cleanup::apply(&self.shared, &self.app_handle, &paths, &[]).await
    }

    pub async fn set_archive_directory(&self, path: Option<String>) -> Result<ArchiveMoveReport, String> {
        crate::service::archive_move::change_folder(&self.shared, &self.app_handle, path).await
    }

    pub async fn retry_archive_move(&self, from: String) -> Result<ArchiveMoveReport, String> {
        crate::service::archive_move::retry(&self.shared, &self.app_handle, from).await
    }

    /// Re-stat the live log: it is the only one still growing
    pub async fn refresh_file_sizes(&self) {
        if let Some(live) = crate::service::cleanup::live_path(&self.shared).await {
            self.shared.directory_index.write().await.refresh_file_size(&live);
        }
    }
}
