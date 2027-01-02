use std::path::PathBuf;
use std::sync::Arc;

use baras_core::config::AppConfigExt;
use baras_core::history::now_iso;
use baras_types::history::{
    AreaUpload, HistoryStatus, ParselyUpload, PullFilter, PullHistoryOverview, PullRow, RunDetail, RunList, RunMeta,
};

use crate::service::cleanup;
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // History
    // ─────────────────────────────────────────────────────────────────────────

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

    pub async fn session_run_links(&self) -> Vec<baras_types::history::RunLink> {
        let Some(filename) = self
            .shared
            .read_session(|s| s.path().file_name().map(|f| f.to_string_lossy().into_owned()))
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

    pub async fn operation_run(&self, filename: String, start_ms: i64) -> Option<RunDetail> {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            index.run_detail(&filename, start_ms, &catalog, &shared.library_meta.locked())
        })
        .await
        .flatten()
    }

    /// An empty meta removes the entry.
    pub fn set_run_meta(&self, filename: &str, start_ms: i64, meta: RunMeta) -> bool {
        self.edit_library_meta(|m| m.set_run(filename, start_ms, meta))
    }

    pub(in crate::service) fn area_catalog(&self) -> Arc<baras_engine::facts::AreaCatalog> {
        cleanup::area_catalog(&self.shared, &self.app_handle)
    }

    /// `stale_only` skips logs whose history is already current.
    pub async fn start_history_backfill(&self, stale_only: bool) -> Result<(), String> {
        crate::service::history::run_backfill(self.shared.clone(), self.app_handle.clone(), stale_only, false).await
    }

    /// It reports `Done { cancelled: true }`.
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

    /// The live log is always behind its history file and is not counted.
    pub async fn history_status(&self) -> HistoryStatus {
        let live = if self.shared.is_live_tailing.load(std::sync::atomic::Ordering::SeqCst) {
            self.active_file_path().await
        } else {
            None
        };
        let mut logs: Vec<String> = {
            let known = self.shared.logs.read().await;
            let logs = known.folder.logs().iter();
            logs.filter(|log| !log.is_empty() && live.as_deref() != Some(log.path.as_path()))
                .map(|log| log.file_name().to_owned())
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

    pub async fn set_area_parsely_link(
        &self,
        path: PathBuf,
        start_line: u64,
        end_line: u64,
        link: String,
        visibility: u8,
    ) -> bool {
        let Some(filename) = path.file_name().and_then(|f| f.to_str()) else {
            return false;
        };
        let upload = ParselyUpload {
            link,
            uploaded_at: now_iso(),
            source_len: None,
            visibility,
        };
        let area = AreaUpload {
            start_line,
            end_line,
            upload,
        };
        self.edit_library_meta(|m| m.set_area_parsely(filename, area))
    }

    /// Of the open log
    pub async fn area_uploads(&self) -> Vec<AreaUpload> {
        let Some(path) = self.active_file_path().await else {
            return Vec::new();
        };
        let Some(filename) = path.file_name().and_then(|f| f.to_str()) else {
            return Vec::new();
        };
        let meta = self.shared.library_meta.locked();
        meta.log(filename).map(|log| log.areas.clone()).unwrap_or_default()
    }

    /// Mtime-based refresh, cheap when unchanged; queried off the async runtime.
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
