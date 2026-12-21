//! Service handle for communicating with the combat service
//!
//! Provides async methods for Tauri commands to interact with the background service.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

use baras_core::EncounterSummary;
use baras_core::context::{AppConfig, AppConfigExt, resolve};
use baras_core::encounter::EncounterState;
use baras_core::game_data::Discipline;
use baras_core::history::{now_iso, start_ms_of};
use baras_types::OverlayType;
use baras_types::history::{
    ArchiveMoveReport, CleanupPlan, CleanupReport, ContentTag, HistoryStatus, LibraryRow, LogStatus, OpenOutcome,
    ParselyUpload, PullFilter, PullHistoryOverview, PullRow, RunDetail, RunList, RunMeta,
};
use tauri::{AppHandle, Emitter};

use super::{AreaVisitInfo, CombatData, LogFileInfo, ServiceCommand, SessionInfo, cleanup};
use crate::state::MutexExt;
use crate::state::SharedState;

/// Handle to communicate with the combat service and query state
#[derive(Clone)]
pub struct ServiceHandle {
    pub cmd_tx: mpsc::Sender<ServiceCommand>,
    pub shared: Arc<SharedState>,
    pub app_handle: AppHandle,
}

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Tailing Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Check if directory watcher is active
    pub fn is_watching(&self) -> bool {
        self.shared.watching.load(Ordering::SeqCst)
    }

    pub async fn active_file(&self) -> Option<String> {
        self.shared
            .with_session(|session| session.active_file.as_ref().map(|p| p.to_string_lossy().to_string()))
            .await
            .unwrap_or(Some("None".to_string()))
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Directory Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Send command to refresh the directory index
    pub async fn refresh_index(&self) -> Result<(), String> {
        self.cmd_tx
            .send(ServiceCommand::RefreshIndex)
            .await
            .map_err(|e| e.to_string())
    }

    /// Send command to restart the directory watcher
    pub async fn restart_watcher(&self) -> Result<(), String> {
        self.cmd_tx
            .send(ServiceCommand::DirectoryChanged)
            .await
            .map_err(|e| e.to_string())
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

    pub async fn set_retained_content(&self, retain: Vec<ContentTag>) -> bool {
        let mut meta = self.shared.library_meta.locked();
        meta.retain = retain;
        if let Err(e) = meta.save() {
            tracing::warn!(error = %e, "Failed to save library.json");
            return false;
        }
        true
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
        let mut meta = self.shared.library_meta.locked();
        meta.set_favorite(&filename, favorite);
        if let Err(e) = meta.save() {
            tracing::warn!(error = %e, "Failed to save library.json");
            return false;
        }
        true
    }

    /// The user's tags and note on one log.
    pub fn set_log_meta(&self, filename: &str, tags: Vec<String>, note: &str) -> bool {
        let mut meta = self.shared.library_meta.locked();
        meta.set_log_meta(filename, tags, note);
        match meta.save() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to save library.json");
                false
            }
        }
    }

    /// Hide or show one pull in Boss Statistics
    pub fn set_pull_hidden(&self, filename: &str, start_ms: i64, hidden: bool) -> bool {
        let mut meta = self.shared.library_meta.locked();
        meta.set_pull_hidden(filename, start_ms, hidden);
        match meta.save() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to save library.json");
                false
            }
        }
    }

    /// Remove a tag from every run of one log (the gray run tags in Log Management)
    pub fn remove_run_tag_for_log(&self, filename: &str, tag: &str) -> bool {
        let mut meta = self.shared.library_meta.locked();
        meta.remove_run_tag_for_log(filename, tag);
        match meta.save() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to save library.json");
                false
            }
        }
    }

    /// Decompress an archived log back into the log directory.
    pub async fn restore_log(&self, filename: String) -> Result<PathBuf, String> {
        // Held for the whole restore, so a move or cleanup can't start mid-way
        let _busy = super::archive_move::Busy::take(&self.shared.archive_busy)?;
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
        let Ok(_busy) = super::archive_move::Busy::take(&self.shared.archive_busy) else {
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
        super::archive_move::change_folder(&self.shared, &self.app_handle, path).await
    }

    pub async fn retry_archive_move(&self, from: String) -> Result<ArchiveMoveReport, String> {
        super::archive_move::retry(&self.shared, &self.app_handle, from).await
    }

    /// Re-stat the live log: it is the only one still growing
    pub async fn refresh_file_sizes(&self) {
        if let Some(live) = super::cleanup::live_path(&self.shared).await {
            self.shared.directory_index.write().await.refresh_file_size(&live);
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Configuration
    // ─────────────────────────────────────────────────────────────────────────

    /// Get the current configuration
    pub async fn config(&self) -> AppConfig {
        self.shared.config.read().await.clone()
    }

    /// Update the configuration
    pub async fn update_config(&self, mut config: AppConfig) -> Result<(), String> {
        let old_config = self.shared.config.read().await.clone();
        let old_dir = old_config.log_directory.clone();
        let new_dir = config.log_directory.clone();

        // Check if grid size changed
        let old_slots =
            old_config.overlay_settings.raid_overlay.grid_columns * old_config.overlay_settings.raid_overlay.grid_rows;
        let new_slots =
            config.overlay_settings.raid_overlay.grid_columns * config.overlay_settings.raid_overlay.grid_rows;

        let alacrity_changed = old_config.alacrity_percent != config.alacrity_percent;
        let latency_changed = old_config.latency_ms != config.latency_ms;
        let timer_display = (old_config.timer_display != config.timer_display).then(|| config.timer_display.clone());
        let new_alacrity = config.alacrity_percent;
        let new_latency = config.latency_ms;
        super::apply_runtime_settings(&config);

        {
            // Against the config in the lock: a move may have changed the
            // archive folder since `old_config` was read
            let mut current = self.shared.config.write().await;
            config.keep_backend_owned(&current);
            config.sync_active_profile();
            *current = config.clone();
        }
        if let Err(e) = config.save() {
            tracing::error!(error = %e, "Failed to save configuration");
        }

        // Update raid registry max slots if grid size changed
        if new_slots != old_slots {
            self.shared.raid_registry.locked().set_max_slots(new_slots);
        }

        // Update effect tracker alacrity/latency if changed
        if (alacrity_changed || latency_changed)
            && let Some(session) = self.shared.session.read().await.as_ref()
        {
            let session = session.read().await;
            if let Some(tracker) = session.effect_tracker() {
                let mut tracker = tracker.locked();
                if alacrity_changed {
                    tracker.set_alacrity(new_alacrity);
                }
                if latency_changed {
                    tracker.set_latency(new_latency);
                }
            }
        }

        if let Some(display) = timer_display {
            if let Some(session) = self.shared.session.read().await.as_ref() {
                session.read().await.set_timer_display(display.clone());
            }
            // turning dynamic timers on or off swaps the reworked bosses' definitions
            let was = self
                .shared
                .dynamic_timers
                .swap(display.dynamic_timers, Ordering::Relaxed);
            if was != display.dynamic_timers {
                self.cmd_tx
                    .send(ServiceCommand::ReloadTimerDefinitions)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }

        if old_dir != new_dir {
            self.cmd_tx
                .send(ServiceCommand::DirectoryChanged)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Session Data
    // ─────────────────────────────────────────────────────────────────────────

    /// Get current session info
    pub async fn session_info(&self) -> Option<SessionInfo> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?;
        let session = session.read().await;
        let cache = session.session_cache.as_ref()?;

        // Extract session start time from active file name
        let start_datetime = session.active_file.as_ref().and_then(|path| {
            let filename = path.file_name()?.to_str()?;
            let (_, datetime) = baras_core::context::parse_log_filename(filename)?;
            Some(datetime)
        });
        // Plain local timestamps: the frontend formats them in the user's clock setting
        const ISO: &str = "%Y-%m-%dT%H:%M:%S";
        let session_start = start_datetime.map(|dt| dt.format(ISO).to_string());

        // Calculate end time (historical only) and duration (always)
        let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);

        // For historical sessions, find the end time
        let end_naive = if !is_live {
            // Try to get end time from last encounter (ISO 8601 format)
            let last_end_time = cache
                .encounter_history
                .summaries()
                .iter()
                .rev()
                .find_map(|s| s.end_time.as_ref())
                .and_then(|iso| chrono::NaiveDateTime::parse_from_str(iso, "%+").ok());

            // Fallback to file modification time if no encounters
            last_end_time.or_else(|| {
                session.active_file.as_ref().and_then(|path| {
                    path.metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .map(|st| chrono::DateTime::<chrono::Local>::from(st).naive_local())
                })
            })
        } else {
            None
        };

        let session_end = end_naive.map(|dt| dt.format(ISO).to_string());

        // Always compute duration: for live sessions use last log event time, for historical use end time
        let duration_formatted = start_datetime.and_then(|start| {
            let end = if is_live {
                // Use the last log line timestamp so duration freezes when session goes stale
                session
                    .last_event_time
                    .unwrap_or_else(|| chrono::Local::now().naive_local())
            } else {
                end_naive?
            };
            let duration = end.signed_duration_since(start);
            let total_mins = duration.num_minutes();
            if total_mins < 60 {
                Some(format!("{}m", total_mins.max(1)))
            } else {
                let hours = total_mins / 60;
                let mins = total_mins % 60;
                if mins == 0 {
                    Some(format!("{}h", hours))
                } else {
                    Some(format!("{}h {}m", hours, mins))
                }
            }
        });

        // Check if this is a stale session. Only relevant for live-tailing mode —
        // historical sessions are inherently "not live".
        // A live session is stale if:
        //   1. The game process is not running, OR
        //   2. The newest log file in the directory is blank (SWTOR rotated to
        //      a new empty file, meaning the player logged out / restarted)
        let stale_session = if is_live {
            if !self.shared.game_running.load(Ordering::SeqCst) {
                true
            } else {
                let index = self.shared.directory_index.read().await;
                index.newest_file().map(|f| f.is_empty).unwrap_or(false)
            }
        } else {
            false
        };

        // Look up discipline icons from the player's discipline name
        let discipline_enum = if cache.player_initialized {
            Discipline::from_name(&cache.player.discipline_name)
        } else {
            None
        };

        Some(SessionInfo {
            player_name: if cache.player_initialized {
                Some(resolve(cache.player.name).to_string())
            } else {
                None
            },
            player_class: if cache.player_initialized {
                Some(cache.player.class_name.clone())
            } else {
                None
            },
            player_discipline: if cache.player_initialized {
                Some(cache.player.discipline_name.clone())
            } else {
                None
            },
            class_icon: discipline_enum.map(|d| d.icon_name().to_string()),
            role_icon: discipline_enum.map(|d| d.role().icon_name().to_string()),
            area_name: if !cache.current_area.area_name.is_empty() {
                Some(cache.current_area.area_name.clone())
            } else {
                None
            },
            in_combat: self.shared.in_combat.load(Ordering::SeqCst),
            encounter_count: cache
                .encounters()
                .filter(|e| e.lifecycle.state != EncounterState::NotStarted)
                .map(|e| e.id + 1)
                .max()
                .unwrap_or(0) as usize,
            session_start,
            session_end,
            duration_formatted,
            stale_session,
            character_mismatch: cache.character_mismatch,
            missing_area: cache.missing_area,
            area_resume_pending: cache.missing_area && session.area_resume_pending(),
        })
    }

    /// Get current combat data (unified for all overlays)
    pub async fn current_combat_data(&self) -> Option<CombatData> {
        super::calculate_combat_data(&self.shared).await
    }

    /// Get encounter history for the current log file
    pub async fn encounter_history(&self) -> Vec<EncounterSummary> {
        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return Vec::new();
        };
        let session = session.read().await;
        let Some(cache) = session.session_cache.as_ref() else {
            return Vec::new();
        };

        cache.encounter_history.summaries().to_vec()
    }

    /// Set the Parsely link for a specific encounter: on the live summary (so
    /// the Data Explorer shows it now) and in `library.json` keyed by the
    /// pull's stable start time (so a re-parse cannot lose it).
    pub async fn set_encounter_parsely_link(&self, encounter_id: u64, link: String, visibility: u8) -> bool {
        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return false;
        };
        let mut session = session.write().await;
        let filename = session
            .active_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|f| f.to_str())
            .map(str::to_string);
        let Some(cache) = session.session_cache.as_mut() else {
            return false;
        };

        let start_ms = cache
            .encounter_history
            .summaries()
            .iter()
            .find(|s| s.encounter_id == encounter_id)
            .and_then(|s| s.start_time.as_deref())
            .and_then(start_ms_of);
        let updated = cache.encounter_history.set_parsely_link(encounter_id, link.clone());
        if updated && let (Some(filename), Some(start_ms)) = (filename, start_ms) {
            let upload = ParselyUpload {
                link,
                uploaded_at: now_iso(),
                source_len: None,
                visibility,
            };
            let mut meta = self.shared.library_meta.locked();
            meta.set_pull_parsely(&filename, start_ms, upload);
            if let Err(e) = meta.save() {
                tracing::warn!(error = %e, "Failed to save library.json");
            }
        }
        updated
    }

    /// Filter options and per-boss pull counts from the history index.
    pub async fn pull_history_overview(&self, filter: PullFilter) -> PullHistoryOverview {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            let meta = shared.library_meta.locked();
            index.overview(&filter, &catalog, &meta)
        })
        .await
        .unwrap_or_default()
    }

    /// Every recorded pull of one boss under `filter`, newest first.
    pub async fn boss_pulls(&self, operation: String, boss: String, filter: PullFilter) -> Vec<PullRow> {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            let meta = shared.library_meta.locked();
            let mut rows = index.pulls(&operation, &boss, &filter, &catalog, &meta);
            for row in &mut rows {
                row.parsely = meta.parsely_link_for(&row.filename, row.start_ms).map(str::to_string);
            }
            rows
        })
        .await
        .unwrap_or_default()
    }

    /// Operation runs under `filter`, newest first, with tags and notes.
    pub async fn operation_runs(&self, filter: PullFilter) -> RunList {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            let meta = shared.library_meta.locked();
            let runs = index.runs(&catalog, &filter, &meta);
            RunList {
                runs,
                tags: meta.run_tags(),
            }
        })
        .await
        .unwrap_or_default()
    }

    /// Every recorded warzone match and arena round, newest first.
    pub async fn pvp_matches(&self) -> Vec<baras_types::history::PvpMatchRow> {
        let mut rows = self
            .with_pull_index(|index| index.pvp_matches())
            .await
            .unwrap_or_default();
        let meta = self.shared.library_meta.locked();
        for r in &mut rows {
            r.hidden = meta.is_pull_hidden(&r.filename, r.start_ms);
        }
        rows
    }

    /// Every recorded training dummy kill, newest first, rated on Parsely.
    pub async fn dummy_parses(&self) -> Vec<baras_types::history::DummyRow> {
        let mut rows = self
            .with_pull_index(|index| index.dummy_parses())
            .await
            .unwrap_or_default();
        {
            let meta = self.shared.library_meta.locked();
            for r in &mut rows {
                r.hidden = meta.is_pull_hidden(&r.filename, r.start_ms);
            }
        }
        self.rate_dummy_rows(&mut rows).await;
        rows
    }

    /// The run each pull of the open log belongs to.
    pub async fn session_run_links(&self) -> Vec<baras_types::history::RunLink> {
        let Some(filename) = self
            .shared
            .with_session(|s| {
                s.active_file
                    .as_ref()?
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
            })
            .await
            .flatten()
        else {
            return Vec::new();
        };
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| index.run_links(&filename, &catalog, &shared.library_meta.locked()))
            .await
            .unwrap_or_default()
    }

    /// One run with its bosses, players and pulls.
    pub async fn operation_run(&self, filename: String, start_ms: i64) -> Option<RunDetail> {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            let meta = shared.library_meta.locked();
            let found = index.run(&filename, start_ms, &catalog, &meta)?;
            // A run can span logs (disconnect, character swap, a relog during trash)
            let histories: Vec<_> = found
                .logs
                .iter()
                .filter_map(|f| {
                    let path = baras_core::history::history_file_for(f).ok()?;
                    let mut loaded = baras_core::history::LogHistory::load(&path).ok()?;
                    // The file keeps the name as logged; the run goes by the current one
                    if let Some(name) = index.character_of(&baras_core::history::history_file_name(f)) {
                        loaded.history.relabel_player(name);
                    }
                    Some(loaded)
                })
                .collect();
            let records: Vec<_> = histories.iter().flat_map(|l| l.history.pulls.iter().cloned()).collect();
            let trash: Vec<_> = histories.iter().flat_map(|l| l.history.trash.iter().cloned()).collect();
            Some(baras_core::history::run_detail(
                found.summary,
                found.rows,
                &records,
                &trash,
                found.window,
                &catalog,
            ))
        })
        .await
        .flatten()
    }

    /// Tags and note for one run; an empty meta removes the entry.
    pub fn set_run_meta(&self, filename: &str, start_ms: i64, meta: RunMeta) -> bool {
        let mut store = self.shared.library_meta.locked();
        store.set_run(filename, start_ms, meta);
        match store.save() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to save library.json");
                false
            }
        }
    }

    pub(super) fn area_catalog(&self) -> Arc<baras_core::history::AreaCatalog> {
        cleanup::area_catalog(&self.shared, &self.app_handle)
    }

    /// Backfill pull history for every log in the configured directory
    /// (background). `stale_only` skips logs whose history is already current.
    pub async fn start_history_backfill(&self, stale_only: bool) -> Result<(), String> {
        super::history::run_backfill(self.shared.clone(), self.app_handle.clone(), stale_only).await
    }

    /// Ask a running backfill to stop; it reports `Done { cancelled: true }`.
    pub fn cancel_history_backfill(&self) {
        if self
            .shared
            .history_backfill_running
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            self.shared
                .history_backfill_cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// History store health: logs, pulls, and files needing a re-scan. The
    /// live log is always behind its history file and is not counted.
    pub async fn history_status(&self) -> HistoryStatus {
        let live = if self.shared.is_live_tailing.load(std::sync::atomic::Ordering::SeqCst) {
            self.active_file_path().await
        } else {
            None
        };
        let mut logs: Vec<String> = {
            let directory = self.shared.directory_index.read().await;
            directory
                .entries()
                .iter()
                .filter(|e| !e.is_empty && live.as_deref() != Some(e.path.as_path()))
                .map(|e| e.filename.clone())
                .collect()
        };
        logs.extend(baras_core::library::archived_logs().into_iter().map(|a| a.filename));
        self.with_pull_index(move |index| {
            let mut status = index.status(live.as_deref());
            // "Need a scan" counts only what a scan covers (log directory + archive):
            // history of a log opened from elsewhere stays out, even when stale
            status.stale = logs
                .iter()
                .filter(|f| index.log_info(f).is_some_and(|(_, stale)| stale))
                .count() as u32;
            status.unscanned = logs.iter().filter(|f| index.log_info(f).is_none()).count() as u32;
            status
        })
        .await
        .unwrap_or_default()
    }

    async fn active_file_path(&self) -> Option<PathBuf> {
        let guard = self.shared.session.read().await;
        let session = guard.as_ref()?;
        session.read().await.active_file.clone()
    }

    /// Record a whole-file Parsely upload against the log in `library.json`.
    pub async fn set_log_parsely_link(&self, path: PathBuf, link: String, visibility: u8) -> bool {
        let Some(filename) = path.file_name().and_then(|f| f.to_str()) else {
            return false;
        };
        let source_len = std::fs::metadata(&path).ok().map(|m| m.len());
        let upload = ParselyUpload {
            link,
            uploaded_at: now_iso(),
            source_len,
            visibility,
        };
        let mut meta = self.shared.library_meta.locked();
        meta.set_log_parsely(filename, upload);
        if let Err(e) = meta.save() {
            tracing::warn!(error = %e, "Failed to save library.json");
        }
        true
    }

    /// Refresh the index against disk (mtime-based, cheap when unchanged) and query it
    /// off the async runtime.
    pub(super) async fn with_pull_index<T: Send + 'static>(
        &self,
        query: impl FnOnce(&baras_core::history::PullIndex) -> T + Send + 'static,
    ) -> Option<T> {
        let log_dir = PathBuf::from(self.config().await.log_directory);
        let shared = self.shared.clone();
        let (out, renamed) = tokio::task::spawn_blocking(move || {
            let index = cleanup::pull_index(&shared, &log_dir);
            (query(&index), index.name_changes())
        })
        .await
        .ok()?;
        self.apply_name_changes(&renamed).await;
        Some(out)
    }

    /// Alacrity presets and profile conditions follow a renamed character.
    /// Nothing is written unless one of them still names the old character.
    async fn apply_name_changes(&self, renamed: &[(String, String)]) {
        if renamed.is_empty() {
            return;
        }
        let mut config = self.shared.config.write().await;
        let mut changed = false;
        for (old, new) in renamed {
            changed |= config.rename_character(old, new);
        }
        if !changed {
            return;
        }
        let saved = baras_core::paths::profiles_dir()
            .map_err(|e| e.to_string())
            .and_then(|dir| config.write_profiles(&dir).map_err(|e| e.to_string()))
            .and_then(|()| config.clone().save().map_err(|e| e.to_string()));
        if let Err(e) = saved {
            tracing::warn!(error = %e, "Failed to save config after a character rename");
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Raid Registry Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Swap two slots in the raid registry
    pub async fn swap_raid_slots(&self, slot_a: u8, slot_b: u8) {
        self.shared.raid_registry.locked().swap_slots(slot_a, slot_b);
        self.refresh_raid_frames().await;
    }

    /// Remove a slot from the raid registry
    pub async fn remove_raid_slot(&self, slot: u8) {
        self.shared.raid_registry.locked().remove_slot(slot);
        self.refresh_raid_frames().await;
    }

    /// Current-area roster for OCR. Names identify; health only supports.
    pub async fn raid_detection_candidates(&self) -> Vec<baras_core::raid_detect::PlayerCandidate> {
        super::raid_detection::raid_detection_candidates(&self.shared).await
    }

    /// Write detection results into the raid registry.
    pub async fn apply_raid_detection(
        &self,
        assignments: Vec<baras_core::raid_detect::RowAssignment>,
        ambiguous_rows: &[u8],
    ) -> usize {
        let remaining = {
            let mut registry = self.shared.raid_registry.locked();
            // The screen is the authority: players the pass did not
            // re-confirm are evicted before the confirmed ones are placed.
            // An ambiguous row is the exception — it read something that
            // fits its occupant among others, and absence of a verdict is
            // not evidence of absence, so the occupant is the tiebreak.
            let mut confirmed: Vec<i64> = assignments.iter().map(|a| a.entity_id).collect();
            confirmed.extend(
                ambiguous_rows
                    .iter()
                    .filter_map(|&row| registry.get_player(row).map(|p| p.entity_id)),
            );
            registry.retain_players(&confirmed);
            registry.assign_slots(
                assignments
                    .into_iter()
                    .filter_map(|a| u8::try_from(a.row).ok().map(|row| (row, a.entity_id, a.name))),
            );
            registry.provisional_len()
        };
        self.refresh_raid_frames().await;
        remaining
    }

    pub async fn apply_provisional_raid_detection(&self, assignments: Vec<(u8, String)>) -> (usize, usize) {
        let counts = {
            let mut registry = self.shared.raid_registry.locked();
            registry.assign_provisional_slots(assignments);
            (registry.provisional_len(), registry.registered_len())
        };
        // New provisionals are the other half of the pairing: match them against
        // players already on the roster.
        if counts.0 > 0 {
            self.shared
                .roster_changed
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.refresh_raid_frames().await;
        counts
    }

    /// Mark the slots whose reading fitted more than one player.
    pub async fn set_ambiguous_slots(&self, slots: Vec<u8>) {
        self.shared.raid_registry.locked().set_ambiguous_slots(slots);
        self.refresh_raid_frames().await;
    }

    /// Clear all raid registry slots
    pub async fn clear_raid_registry(&self) {
        self.shared.raid_registry.locked().clear();
        self.refresh_raid_frames().await;
    }

    /// Trigger immediate raid frame refresh
    pub async fn refresh_raid_frames(&self) {
        let _ = self.cmd_tx.send(ServiceCommand::RefreshRaidFrames).await;
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Timer Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Reload timer/boss definitions from disk and update active session
    pub async fn reload_timer_definitions(&self) -> Result<(), String> {
        self.cmd_tx
            .send(ServiceCommand::ReloadTimerDefinitions)
            .await
            .map_err(|e| e.to_string())
    }

    /// Reload effect definitions from disk and update active session
    pub async fn reload_effect_definitions(&self) -> Result<(), String> {
        self.cmd_tx
            .send(ServiceCommand::ReloadEffectDefinitions)
            .await
            .map_err(|e| e.to_string())
    }

    // ─────────────────────────────────────────────────────────────────────────
    // File Browser Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Open a historical file (pauses live tailing)
    /// Queue a historical open. Returns `Ok(false)` when the same file is
    /// already queued or being parsed, so the click is a no-op.
    pub async fn open_historical_file(
        &self,
        path: PathBuf,
        select_encounter: Option<u64>,
    ) -> Result<OpenOutcome, String> {
        if self.shared.pending_opens.locked().contains(&path) {
            return Ok(OpenOutcome::AlreadyParsing);
        }
        // A pull of the log already loaded (historical or live): just focus it.
        // Whole-log opens still re-parse, since only the select event switches tabs.
        if let Some(id) = select_encounter
            && self.active_file_path().await.as_ref() == Some(&path)
        {
            let _ = self.app_handle.emit("select-encounter", id);
            return Ok(OpenOutcome::AlreadyOpen);
        }
        if !self.shared.pending_opens.locked().insert(path.clone()) {
            return Ok(OpenOutcome::AlreadyParsing);
        }
        self.cmd_tx
            .send(ServiceCommand::OpenHistoricalFile { path, select_encounter })
            .await
            .map(|()| OpenOutcome::Parsing)
            .map_err(|e| e.to_string())
    }

    /// Resume live tailing (switch to newest file)
    pub async fn resume_live_tailing(&self) -> Result<(), String> {
        self.cmd_tx
            .send(ServiceCommand::ResumeLiveTailing)
            .await
            .map_err(|e| e.to_string())
    }

    /// Check if in live tailing mode
    pub fn is_live_tailing(&self) -> bool {
        self.shared.is_live_tailing.load(Ordering::SeqCst)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Overlay Status Flags (for skipping work in effects loop)
    // ─────────────────────────────────────────────────────────────────────────

    /// Point every data flag at whether its overlays are running, so the effects loop
    /// computes only what is shown
    pub fn sync_overlay_active(&self, running: impl Fn(OverlayType) -> bool) {
        let s = &self.shared;
        let flags = [
            (&s.raid_overlay_active, running(OverlayType::Raid)),
            (&s.boss_health_overlay_active, running(OverlayType::BossHealth)),
            // The service loop computes both timer overlays from one flag
            (
                &s.timer_overlay_active,
                running(OverlayType::TimersA) || running(OverlayType::TimersB),
            ),
            (&s.boss_priority_overlay_active, running(OverlayType::BossPriority)),
            (&s.effects_a_overlay_active, running(OverlayType::EffectsA)),
            (&s.effects_b_overlay_active, running(OverlayType::EffectsB)),
            (&s.effects_c_overlay_active, running(OverlayType::EffectsC)),
            (&s.cooldowns_overlay_active, running(OverlayType::Cooldowns)),
            (&s.cooldowns_b_overlay_active, running(OverlayType::CooldownsB)),
            (&s.dot_tracker_overlay_active, running(OverlayType::DotTracker)),
            (&s.ability_cast_overlay_active, running(OverlayType::AbilityCast)),
        ];
        for (flag, active) in flags {
            flag.store(active, Ordering::SeqCst);
        }
    }

    /// Load or drop the Boss Priority board NPCs' models: when the user shows the overlay
    /// or turns it off, never on a hide (the reload resets a running pull)
    pub fn set_board_models(&self, wanted: bool) {
        if self.shared.boss_board_enabled.swap(wanted, Ordering::SeqCst) != wanted {
            let _ = self.cmd_tx.try_send(ServiceCommand::ReloadTimerDefinitions);
        }
    }

    /// Set rearrange mode flag (for rendering loop to bypass gates)
    pub fn set_rearrange_mode(&self, enabled: bool) {
        self.shared.rearrange_mode.store(enabled, Ordering::SeqCst);
    }

    /// Emit overlay status changed event to notify frontend UI
    /// Called when visibility, move mode, or rearrange mode changes
    pub fn emit_overlay_status_changed(&self) {
        let _ = self.app_handle.emit("overlay-status-changed", ());
    }

    /// Get current notes data from loaded boss definitions
    /// Returns the first boss with notes, or None if no notes are available
    pub async fn get_current_notes(&self) -> Option<baras_overlay::NotesData> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?;
        let session = session.read().await;
        let cache = session.session_cache.as_ref()?;

        // Get boss definitions from cache via public accessor
        let definitions = cache.boss_definitions();

        // Find first boss with notes
        for boss in definitions.iter() {
            if let Some(notes) = &boss.notes
                && !notes.is_empty()
            {
                return Some(baras_overlay::NotesData {
                    text: notes.clone(),
                    boss_name: boss.name.clone(),
                });
            }
        }

        None
    }

    /// Get list of bosses with notes status for the current area
    pub async fn get_area_bosses_for_notes(&self) -> Result<Vec<crate::commands::BossNotesInfo>, String> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let cache = session.session_cache.as_ref().ok_or("No session cache")?;

        let definitions = cache.boss_definitions();

        let bosses: Vec<crate::commands::BossNotesInfo> = definitions
            .iter()
            .map(|boss| crate::commands::BossNotesInfo {
                id: boss.id.clone(),
                name: boss.name.clone(),
                has_notes: boss.notes.as_ref().is_some_and(|n| !n.is_empty()),
            })
            .collect();

        Ok(bosses)
    }

    /// Send notes for a specific boss to the overlay
    pub async fn select_boss_notes(&self, boss_id: &str) -> Result<(), String> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let cache = session.session_cache.as_ref().ok_or("No session cache")?;

        let definitions = cache.boss_definitions();

        // Find the boss by ID
        let boss = definitions
            .iter()
            .find(|b| b.id == boss_id)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        // Send notes to overlay (even if empty, to allow clearing)
        let notes_data = baras_overlay::NotesData {
            text: boss.notes.clone().unwrap_or_default(),
            boss_name: boss.name.clone(),
        };

        // Send via the overlay channel
        let _ = self
            .cmd_tx
            .send(super::ServiceCommand::SendNotesToOverlay(notes_data))
            .await;

        Ok(())
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Operation Timer
    // ─────────────────────────────────────────────────────────────────────────

    /// Start the operation timer manually
    pub async fn start_operation_timer(&self) -> Result<(), String> {
        self.cmd_tx
            .send(super::ServiceCommand::StartOperationTimer)
            .await
            .map_err(|e| e.to_string())
    }

    /// Stop the operation timer
    pub async fn stop_operation_timer(&self) -> Result<(), String> {
        self.cmd_tx
            .send(super::ServiceCommand::StopOperationTimer)
            .await
            .map_err(|e| e.to_string())
    }

    /// Reset the operation timer
    pub async fn reset_operation_timer(&self) -> Result<(), String> {
        self.cmd_tx
            .send(super::ServiceCommand::ResetOperationTimer)
            .await
            .map_err(|e| e.to_string())
    }

    /// Get the current operation timer state
    pub fn operation_timer_state(&self) -> super::OperationTimerState {
        // Return a snapshot copy - can't return the actual state due to mutex
        let timer = self.shared.operation_timer.locked();
        super::OperationTimerState {
            started_at: timer.started_at,
            accumulated_secs: timer.accumulated_secs,
            manually_started: timer.manually_started,
            manually_stopped: timer.manually_stopped,
            operation_name: timer.operation_name.clone(),
            op_instance: timer.op_instance,
            exited_at: timer.exited_at,
        }
    }

    /// Check if the operation timer is currently running
    pub fn is_operation_timer_running(&self) -> bool {
        self.shared
            .operation_timer
            .lock()
            .map(|t| t.is_running())
            .unwrap_or(false)
    }
}
