//! History store: pulls, runs, matches and backfill

use std::path::PathBuf;
use std::sync::Arc;

use baras_core::context::AppConfigExt;
use baras_core::history::now_iso;
use baras_types::history::{
    HistoryStatus, ParselyUpload, PullFilter, PullHistoryOverview, PullRow, RunDetail, RunList, RunMeta,
};

use crate::service::cleanup;
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // History
    // ─────────────────────────────────────────────────────────────────────────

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
        self.edit_library_meta(|m| m.set_run(filename, start_ms, meta))
    }

    pub(in crate::service) fn area_catalog(&self) -> Arc<baras_core::history::AreaCatalog> {
        cleanup::area_catalog(&self.shared, &self.app_handle)
    }

    /// Backfill pull history for every log in the configured directory
    /// (background). `stale_only` skips logs whose history is already current.
    pub async fn start_history_backfill(&self, stale_only: bool) -> Result<(), String> {
        crate::service::history::run_backfill(self.shared.clone(), self.app_handle.clone(), stale_only).await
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
        self.edit_library_meta(|m| m.set_log_parsely(filename, upload));
        true
    }

    /// Refresh the index against disk (mtime-based, cheap when unchanged) and query it
    /// off the async runtime.
    pub(in crate::service) async fn with_pull_index<T: Send + 'static>(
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
        let renamed = self
            .edit_config(|config| {
                let mut changed = false;
                for (old, new) in renamed {
                    changed |= config.rename_character(old, new);
                }
                if changed {
                    let dir = baras_core::paths::profiles_dir().map_err(|e| e.to_string())?;
                    config.write_profiles(&dir).map_err(|e| e.to_string())?;
                }
                Ok(())
            })
            .await;
        if let Err(e) = renamed {
            tracing::warn!(error = %e, "Failed to save config after a character rename");
        }
    }
}
