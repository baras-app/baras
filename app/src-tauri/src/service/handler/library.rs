use baras_engine::GameTime;
use std::collections::HashMap;
use std::path::PathBuf;

use baras_core::history::{LibraryMeta, PullIndex, history_file_name};
use baras_engine::log::LogEntry;
use baras_types::history::{ArchiveMoveReport, CleanupPlan, CleanupReport, ContentTag, LibraryRow, LogStatus};

use crate::service::{AreaVisitInfo, LogFileInfo, ServiceCommand, cleanup};
use crate::state::MutexExt;

use super::ServiceHandle;

/// A log that goes on after a crash may not say whose it is: its history does
fn character_name(log: &LogEntry, pulls: &PullIndex) -> Option<String> {
    if let Some(player) = log.contents.as_ref().and_then(|contents| contents.player.as_ref()) {
        return Some(player.name.clone());
    }
    let recorded = pulls.character_of(&history_file_name(log.file_name()));
    recorded
        .filter(|name| !name.is_empty() && *name != "Unknown")
        .map(str::to_owned)
}

fn shown_date(at: GameTime) -> String {
    at.naive().format("%Y-%m-%d %-H:%M").to_string()
}

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Directory Operations
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn refresh_index(&self) -> Result<(), String> {
        self.send(ServiceCommand::RefreshIndex)
    }

    pub async fn restart_watcher(&self) -> Result<(), String> {
        self.send(ServiceCommand::DirectoryChanged)
    }

    pub async fn log_files(&self) -> Vec<LogFileInfo> {
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let catalog = self.area_catalog();
        let logs = self.shared.logs.read().await;
        let shared = self.shared.clone();
        tokio::task::block_in_place(|| {
            let pulls = cleanup::pull_index(&shared, &log_dir);
            let meta = shared.library_meta.locked();

            // Numbered per character and day, oldest first
            let mut sessions: HashMap<(String, chrono::NaiveDate), u32> = HashMap::new();
            let mut files: Vec<LogFileInfo> = logs
                .folder
                .logs()
                .iter()
                .map(|log| {
                    let character_name = character_name(log, &pulls);
                    let display_name = match &character_name {
                        Some(name) => {
                            let session = sessions
                                .entry((name.clone(), log.started_at.naive().date()))
                                .or_default();
                            *session += 1;
                            format!("{name} Session {session}")
                        }
                        None => "Waiting for player...".to_string(),
                    };
                    let facts = pulls.facts_for(log.file_name());
                    let areas = baras_core::library::log_areas(log.contents.as_ref(), facts, &catalog).map(|areas| {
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
                        path: log.path.to_string_lossy().into_owned(),
                        display_name,
                        character_name,
                        date: shown_date(log.started_at),
                        day_of_week: log.started_at.naive().format("%A").to_string(),
                        is_empty: log.is_empty(),
                        file_size: log.size,
                        areas,
                        parsely: meta
                            .log(log.file_name())
                            .and_then(|m| m.parsely.as_ref().map(|p| p.link.clone())),
                    }
                })
                .collect();
            files.reverse();
            files
        })
    }

    pub async fn log_directory_size(&self) -> u64 {
        let logs = self.shared.logs.read().await;
        logs.folder.logs().iter().map(|log| log.size).sum()
    }

    pub async fn log_file_count(&self) -> usize {
        self.shared.logs.read().await.folder.logs().len()
    }

    pub async fn preview_log_cleanup(&self) -> CleanupPlan {
        let live = cleanup::live_path(&self.shared).await;
        cleanup::plan(&self.shared, &self.app_handle, live.as_deref()).await
    }

    pub async fn run_log_cleanup(&self) -> CleanupReport {
        cleanup::run(&self.shared, &self.app_handle).await
    }

    pub async fn retained_content(&self) -> Vec<ContentTag> {
        self.shared.library_meta.locked().retain.clone()
    }

    /// False when the save failed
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

    pub async fn library(&self) -> Vec<LibraryRow> {
        let open = self.active_file_path().await;
        let tailing = self.shared.is_live_tailing.load(std::sync::atomic::Ordering::SeqCst);
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let shared = self.shared.clone();
        let catalog = self.area_catalog();
        let logs = self.shared.logs.read().await;
        tokio::task::block_in_place(|| {
            let pulls = cleanup::pull_index(&shared, &log_dir);
            let meta = shared.library_meta.locked();
            let patch = |at: GameTime| {
                baras_engine::game_data::game_version_at(&at.naive().format("%Y-%m-%dT%H:%M").to_string()).to_string()
            };
            let mut rows_out: Vec<LibraryRow> = logs
                .folder
                .logs()
                .iter()
                .map(|log| {
                    let filename = log.file_name();
                    let info = pulls.log_info(filename);
                    let rows = info.map_or(&[][..], |(r, _)| r);
                    let is_open = open.as_deref() == Some(log.path.as_path());
                    let status = if is_open && tailing {
                        LogStatus::Live
                    } else {
                        match info {
                            Some((_, true)) => LogStatus::Stale,
                            Some((_, false)) => LogStatus::Indexed,
                            None => LogStatus::NoHistory,
                        }
                    };
                    let log_meta = meta.log(filename);
                    let facts = pulls.facts_for(filename);
                    let log_areas =
                        baras_core::library::log_areas(log.contents.as_ref(), facts, &catalog).unwrap_or_default();
                    LibraryRow {
                        link: facts.map(|f| f.link()).unwrap_or_default(),
                        content: baras_core::library::content_tags(&log_areas, rows),
                        path: log.path.to_string_lossy().into_owned(),
                        filename: filename.to_owned(),
                        game_version: patch(log.started_at),
                        date: shown_date(log.started_at),
                        character: character_name(log, &pulls),
                        server: rows.first().map(|r| r.server.clone()).unwrap_or_default(),
                        size: log.size,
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
                        run_tags: meta.run_tags_for_log(filename),
                        note: log_meta.map(|m| m.note.clone()).unwrap_or_default(),
                        parsely: log_meta.and_then(|m| m.parsely.as_ref().map(|p| p.link.clone())),
                        parsely_fights: meta.pull_parsely_count(filename),
                    }
                })
                .collect();
            // Archived logs are no longer in the folder.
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
                let log_areas =
                    baras_core::library::log_areas(logs.archived_contents(&a), facts, &catalog).unwrap_or_default();
                let created = baras_core::log_folder::parse_log_filename(&a.filename).map(|(_, dt)| dt);
                rows_out.push(LibraryRow {
                    link: facts.map(|f| f.link()).unwrap_or_default(),
                    content: baras_core::library::content_tags(&log_areas, rows),
                    path: a.path.to_string_lossy().into_owned(),
                    game_version: created.map(patch).unwrap_or_default(),
                    date: created.map(shown_date).unwrap_or_default(),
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

    pub fn set_log_meta(&self, filename: &str, tags: Vec<String>, note: &str) -> bool {
        self.edit_library_meta(|m| m.set_log_meta(filename, tags, note))
    }

    pub fn set_pull_hidden(&self, filename: &str, start_ms: i64, hidden: bool) -> bool {
        self.edit_library_meta(|m| m.set_pull_hidden(filename, start_ms, hidden))
    }

    pub fn remove_run_tag_for_log(&self, filename: &str, tag: &str) -> bool {
        self.edit_library_meta(|m| m.remove_run_tag_for_log(filename, tag))
    }

    pub async fn restore_log(&self, filename: String) -> Result<PathBuf, String> {
        // Held for the whole restore, so a move or cleanup can't start mid-way
        let _busy = crate::service::archive_move::Busy::take(&self.shared.archive_busy)?;
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let restored = cleanup::with_library(&self.shared, None, |lib| {
            baras_core::library::restore(lib, &log_dir, &filename).map_err(|e| e.to_string())
        })
        .await?;
        cleanup::save_logs(&self.shared, &self.app_handle).await;
        Ok(restored)
    }

    /// Favorites included: a deliberate delete outranks the favorite guard.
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
        cleanup::save_logs(&self.shared, &self.app_handle).await;
        report
    }

    pub async fn archive_logs(&self, paths: Vec<PathBuf>) -> baras_types::history::CleanupReport {
        cleanup::apply(&self.shared, &self.app_handle, &paths, &[]).await
    }

    pub async fn set_archive_directory(&self, path: Option<String>) -> Result<ArchiveMoveReport, String> {
        crate::service::archive_move::change_folder(&self.shared, &self.app_handle, path).await
    }

    pub async fn retry_archive_move(&self, from: String) -> Result<ArchiveMoveReport, String> {
        crate::service::archive_move::retry(&self.shared, &self.app_handle, from).await
    }

    /// The only log still growing
    pub async fn refresh_file_sizes(&self) {
        if let Some(live) = crate::service::cleanup::live_path(&self.shared).await {
            self.shared.logs.write().await.folder.look_at(&live);
        }
    }
}
