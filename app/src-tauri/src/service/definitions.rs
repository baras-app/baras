//! Area, boss, timer and effect definition loading

use super::{CombatService, OverlayUpdate, ServiceHandle};
use crate::state::{MutexExt, SharedState};
use baras_core::DefinitionSet;
use baras_core::boss::LoadedBoss;
use baras_core::context::{DefinitionLoader, resolve};
use baras_core::effects::UserEffects;
use baras_overlay::{NotesData, OverlayData};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{debug, error, info, warn};

/// Bundled effect definitions from app resources (`definitions/effects`)
pub(crate) fn load_bundled_effects(app_handle: &AppHandle) -> DefinitionSet {
    let mut set = DefinitionSet::new();
    if let Some(dir) = app_handle
        .path()
        .resolve("definitions/effects", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|p| p.exists())
    {
        set.add_from_dir(&dir);
    }
    set
}

/// In the config dir after the timer preference migration changed something, until the notice shows
pub const TIMER_PREFS_NOTICE: &str = "timer_prefs_notice.json";

impl CombatService {
    /// Build area index from encounter definition files (lightweight - only reads headers)
    pub(super) fn build_area_index(app_handle: &AppHandle) -> baras_core::boss::AreaIndex {
        use baras_core::boss::build_area_index;

        // Bundled definitions: shipped with the app in resources
        let bundled_dir = crate::paths::bundled_encounters_dir(app_handle);

        // Custom definitions: user's config directory
        let custom_dir = baras_core::paths::user_encounters_dir();

        // Once per reworked boss: edits made to its old timers move aside so they stay on the legacy timers
        if let (Some(bundled), Some(user)) = (&bundled_dir, &custom_dir) {
            match baras_core::boss::migrate_legacy_customs(bundled, user) {
                Ok(0) => {}
                Ok(n) => tracing::info!(
                    files = n,
                    "Moved custom edits of reworked bosses to legacy custom files"
                ),
                Err(e) => warn!(error = %e, "Failed to move custom edits of reworked bosses"),
            }
        }

        // Once: cosmetic edits in custom timer copies become preferences, so timer fixes reach them
        if let (Some(bundled), Some(user), Some(prefs)) =
            (&bundled_dir, &custom_dir, baras_core::paths::timer_preferences_file())
        {
            Self::migrate_timer_preferences(bundled, user, &prefs);
        }

        let mut index = baras_core::boss::AreaIndex::new();

        // Build index from bundled directory
        if let Some(ref path) = bundled_dir
            && path.exists()
        {
            match build_area_index(path) {
                Ok(area_index) => index.extend(area_index),
                Err(e) => warn!(path = %path.display(), error = %e, "Failed to build bundled area index"),
            }
        }

        // Build index from custom directory (can override bundled)
        if let Some(ref path) = custom_dir
            && path.exists()
        {
            match build_area_index(path) {
                Ok(area_index) => index.extend(area_index),
                Err(e) => warn!(path = %path.display(), error = %e, "Failed to build custom area index"),
            }
        }

        index
    }

    /// Index the areas of every log not in the area cache yet, on a blocking
    /// thread (whole-log reads must not hold an async worker, least of all
    /// while a cloud-only log downloads). One run at a time: a trigger during
    /// a run queues exactly one more pass.
    pub(super) fn spawn_area_indexer(
        shared: Arc<SharedState>,
        area_index: Arc<baras_core::boss::AreaIndex>,
        app_handle: AppHandle,
    ) {
        if shared.area_indexing.swap(true, Ordering::SeqCst) {
            shared.area_index_rerun.store(true, Ordering::SeqCst);
            return;
        }
        tauri::async_runtime::spawn_blocking(move || {
            loop {
                loop {
                    index_log_areas(&shared, &area_index, &app_handle);
                    if !shared.area_index_rerun.swap(false, Ordering::SeqCst) {
                        break;
                    }
                }
                shared.area_indexing.store(false, Ordering::SeqCst);
                // A trigger that landed between the last check and the store
                // above found the flag still held; pick it up unless another
                // run already did
                if !shared.area_index_rerun.swap(false, Ordering::SeqCst)
                    || shared.area_indexing.swap(true, Ordering::SeqCst)
                {
                    break;
                }
            }
        });
    }

    /// The session's area loader: bundled definitions merged with the user's, over the current area index
    pub(super) fn definition_loader(&self) -> Arc<DefinitionLoader> {
        let area_index = Arc::clone(&self.area_index);
        let user_dir = baras_core::paths::user_encounters_dir();
        let shared = Arc::clone(&self.shared);
        Arc::new(Box::new(move |area_id| {
            let legacy = !shared.dynamic_timers.load(Ordering::Relaxed);
            baras_core::boss::load_area_definitions(&area_index, area_id, user_dir.as_deref(), legacy)
        }))
    }

    /// Switch to the alacrity saved for the local player's discipline. Live
    /// only: opening an old log must not change the user's settings.
    pub(super) async fn apply_alacrity_preset(&self) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }
        let Some(session) = self.shared.session.read().await.clone() else {
            return;
        };
        let Some((discipline, player)) = session.read().await.session_cache.as_ref().and_then(|cache| {
            let player = &cache.player;
            cache
                .player_initialized
                .then(|| (player.discipline_name.clone(), resolve(player.name).to_string()))
        }) else {
            return;
        };
        // The config change sets the effect tracker's alacrity
        let applied = self
            .app_handle
            .state::<ServiceHandle>()
            .edit_config(|config| {
                let value = baras_types::AlacrityPreset::find(&config.alacrity_presets, &discipline, &player)
                    .map(|p| p.alacrity_percent)
                    .filter(|v| *v != config.alacrity_percent);
                config.alacrity_percent = value.unwrap_or(config.alacrity_percent);
                Ok(value)
            })
            .await;
        match applied {
            Ok(Some(value)) => {
                info!(value, %discipline, "Applied saved alacrity");
                let _ = self.app_handle.emit("alacrity-auto-set", value);
            }
            Err(e) => error!(error = %e, "Failed to save the alacrity preset"),
            Ok(None) => {}
        }
    }

    /// Run the one-time timer preference migration; a history that cannot be read skips it whole.
    /// What it did is left in [`TIMER_PREFS_NOTICE`] for the one-time notice
    fn migrate_timer_preferences(bundled: &std::path::Path, user: &std::path::Path, prefs: &std::path::Path) {
        use baras_core::timers::history::{TIMER_HISTORY_FILE, TimerHistory};
        if user.join(baras_core::boss::TIMER_PREFS_MARKER).exists() {
            return;
        }
        let history = match TimerHistory::load(&bundled.join(TIMER_HISTORY_FILE)) {
            Ok(history) => history,
            Err(e) => return warn!(error = %e, "Timer history unreadable, timer preference migration skipped"),
        };
        match baras_core::boss::migrate_timer_preferences(bundled, user, prefs, &history, false) {
            Ok(report) if report.is_empty() => {}
            Ok(report) => {
                info!(?report, "Moved custom timer edits into preferences");
                if let Some(dir) = baras_core::paths::data_dir()
                    && let Ok(json) = serde_json::to_vec(&report)
                    && let Err(e) = baras_core::atomic_write::write_atomic(&dir.join(TIMER_PREFS_NOTICE), &json)
                {
                    warn!(error = %e, "Failed to write the timer preference notice");
                }
            }
            Err(e) => warn!(error = %e, "Timer preference migration failed, files left as they were"),
        }
    }

    /// Initialize the icon cache for ability icons
    pub(super) fn init_icon_cache(app_handle: &AppHandle) -> Option<Arc<baras_overlay::icons::IconCache>> {
        use baras_overlay::icons::IconCache;

        debug!("Initializing icon cache");

        // Try bundled resources first, fall back to dev path
        let icons_dir = app_handle
            .path()
            .resolve("icons", tauri::path::BaseDirectory::Resource)
            .ok()
            .filter(|p| p.exists())
            .unwrap_or_else(|| {
                // Dev fallback: relative to project root
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .ancestors()
                    .nth(2)
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("assets/icons")
            });

        debug!(path = ?icons_dir, "Looking for icons");

        let csv_path = icons_dir.join("icons.csv");
        let zip_path = icons_dir.join("icons.zip");

        if !csv_path.exists() || !zip_path.exists() {
            debug!(
                path = ?icons_dir,
                csv_exists = csv_path.exists(),
                zip_exists = zip_path.exists(),
                "Icon files not found"
            );
            return None;
        }

        match IconCache::new(&csv_path, &zip_path, 200) {
            Ok(cache) => {
                info!(path = ?icons_dir, "Loaded icon cache");
                Some(Arc::new(cache))
            }
            Err(e) => {
                error!(error = %e, "Failed to load icon cache");
                None
            }
        }
    }

    /// Clean up old user effects directory structure (pre-delta architecture)
    fn cleanup_old_effects_dir() {
        let Some(old_dir) = baras_core::paths::definitions_dir().map(|p| p.join("effects")) else {
            return;
        };

        if old_dir.is_dir() {
            debug!(path = ?old_dir, "Removing old effects directory");
            if let Err(e) = std::fs::remove_dir_all(&old_dir) {
                error!(error = %e, path = ?old_dir, "Failed to remove old effects directory");
            }
        }
    }

    /// Bundled definitions with the user's overrides (`definitions/effects.toml`) applied
    pub(super) fn load_effect_definitions(app_handle: &AppHandle) -> DefinitionSet {
        // Clean up old directory structure on first run after update
        Self::cleanup_old_effects_dir();

        let bundled = load_bundled_effects(app_handle);
        let Some(path) = UserEffects::default_path() else {
            return bundled;
        };
        match UserEffects::load(&path, &bundled) {
            Ok(user) => user.apply(&bundled),
            Err(e) => {
                error!(error = %e, "Failed to load user effects");
                bundled
            }
        }
    }
}

impl CombatService {
    /// Reload effect definitions from disk and update the active session
    pub(super) async fn reload_effect_definitions(&mut self) {
        self.definitions = Self::load_effect_definitions(&self.app_handle);

        if let Some(session) = self.shared.session.read().await.as_ref() {
            let session = session.read().await;
            session.set_definitions(self.definitions.clone());
        }
    }

    /// Reload timer and boss definitions from disk and update the active session.
    /// Invalidates the timer cache first to ensure definitions actually reload.
    pub(super) async fn reload_timer_definitions(&mut self) {
        self.area_index = Arc::new(Self::build_area_index(&self.app_handle));

        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return;
        };
        let mut session = session.write().await;
        // The new index, so a file created in the editor loads on its area's next entry
        session.set_definition_loader(self.definition_loader());

        let current_area = self.shared.current_area_id.load(Ordering::SeqCst);
        if current_area == 0 {
            return;
        }
        let Some(defs) = session.load_area_definitions(current_area) else {
            return;
        };

        // Send notes from boss definitions to overlay (first boss with notes)
        self.send_notes_from_bosses(&defs.bosses);

        session.set_boss_board(self.shared.boss_board_enabled.load(Ordering::Relaxed));
        // Invalidate timer cache to ensure definitions actually reload
        // (bypasses fingerprint optimization for user-triggered reloads)
        if let Some(timer_mgr) = session.timer_manager()
            && let Ok(mut mgr) = timer_mgr.lock()
        {
            mgr.invalidate_definitions_cache();
        }
        session.install_area_definitions(current_area, defs, true);
    }

    /// Send notes from boss definitions to the notes overlay (only in live mode)
    pub(super) fn send_notes_from_bosses(&self, bosses: &[LoadedBoss]) {
        // Only send notes in live tailing mode (not for historical files)
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }

        let notes = first_boss_notes(bosses).unwrap_or_default();
        let _ = self.overlay_tx.try_send(OverlayUpdate::Data(OverlayData::Notes(notes)));
    }
}

/// Notes of the first boss that has any; the notes overlay shows one boss at a time
pub(super) fn first_boss_notes(bosses: &[LoadedBoss]) -> Option<NotesData> {
    bosses.iter().find_map(|boss| {
        boss.notes.as_ref().filter(|n| !n.is_empty()).map(|notes| NotesData {
            text: notes.clone(),
            boss_name: boss.name.clone(),
        })
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Area indexing pass
// ─────────────────────────────────────────────────────────────────────────────

/// One pass of the area indexer. Blocking: call from a blocking thread.
/// Results merge into the shared cache rather than replacing it, so a rekey,
/// archive or restore that lands during the pass is kept.
fn index_log_areas(shared: &SharedState, area_index: &baras_core::boss::AreaIndex, app_handle: &AppHandle) {
    use baras_core::context::{FileAreaIndex, LogAreaCache, SCAN_VERSION, default_cache_path, extract_areas_from_file};
    use std::collections::HashSet;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    const NEWEST_FILE_SETTLE: Duration = Duration::from_secs(600);
    const SAVE_EVERY: usize = 25;

    let Some(cache_path) = default_cache_path() else {
        warn!("Could not determine area cache path");
        return;
    };
    // First pass of the run: the shared cache starts from disk
    {
        let mut cache = shared.area_cache.blocking_write();
        if cache.is_empty() {
            *cache = LogAreaCache::load_from_disk(&cache_path);
            debug!(cached_files = cache.len(), "Loaded area cache from disk");
        }
    }
    let save = || {
        let cache = shared.area_cache.blocking_read();
        if let Err(e) = cache.save_to_disk(&cache_path) {
            warn!(error = %e, "Failed to save area cache to disk");
        }
    };

    // Get known area IDs from boss definitions
    let mut known_area_ids: HashSet<i64> = area_index.keys().copied().collect();
    if known_area_ids.is_empty() {
        debug!("No area definitions found, skipping area indexing");
        return;
    }
    // Warzones and arenas have no definitions but are content too
    known_area_ids.extend(baras_core::game_data::pvp_area_ids());

    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);

    // Collect file paths to scan, then release the locks
    let files_to_scan: Vec<(PathBuf, u64, u64)> = {
        let index = shared.directory_index.blocking_read();
        let cache = shared.area_cache.blocking_read();
        let failed = shared.area_index_failed.locked();
        let newest_path = index.newest_file().map(|f| f.path.clone());
        index
            .entries()
            .iter()
            .filter(|e| !e.is_empty)
            .filter_map(|e| {
                let meta = std::fs::metadata(&e.path).ok();
                let modified = meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or(UNIX_EPOCH);
                let len = meta.map_or(e.file_size, |m| m.len());
                // Skip the newest file only while the game is still writing
                // it; a finished one indexes like any other
                if Some(&e.path) == newest_path.as_ref() && modified.elapsed().is_ok_and(|age| age < NEWEST_FILE_SETTLE)
                {
                    return None;
                }
                let modified_secs = secs(modified);
                (cache.needs_update(&e.path, modified) && !failed.should_skip(&e.path, len, modified_secs))
                    .then(|| (e.path.clone(), len, modified_secs))
            })
            .collect()
    };

    if !files_to_scan.is_empty() {
        debug!(files_to_scan = files_to_scan.len(), "Starting background area indexing");
    }
    let mut scanned = 0;
    let mut batch = Vec::new();
    for (path, len, modified_secs) in files_to_scan {
        match extract_areas_from_file(&path, &known_area_ids) {
            Ok(areas) => {
                shared.area_index_failed.locked().clear(&path);
                batch.push((
                    path,
                    FileAreaIndex {
                        modified_secs,
                        areas,
                        scanned_with: SCAN_VERSION,
                    },
                ));
                scanned += 1;
            }
            Err(e) => {
                debug!(path = %path.display(), error = %e, "Failed to extract areas from file");
                shared.area_index_failed.locked().record(&path, len, modified_secs);
            }
        }

        // Persist progress now and then: a restart resumes instead of
        // starting over, and the Library sees areas as they land
        if batch.len() >= SAVE_EVERY {
            shared.area_cache.blocking_write().absorb(std::mem::take(&mut batch));
            save();
            let _ = app_handle.emit("log-files-changed", ());
        }
    }

    // Prune entries for deleted files, except archives while their folder is
    // moving or unreachable: their classifications can't be rebuilt
    let keep_archives = shared.archive_busy.load(Ordering::SeqCst)
        || shared.config.blocking_read().archive_move_from.is_some()
        || !baras_core::library::archive_reachable();
    let pruned = {
        let mut cache = shared.area_cache.blocking_write();
        cache.absorb(batch);
        let before = cache.len();
        cache.prune_missing(keep_archives);
        before - cache.len()
    };
    if pruned > 0 {
        debug!(pruned, "Pruned stale entries from area cache");
    }

    if scanned > 0 || pruned > 0 {
        save();
        info!(scanned, pruned, "Area indexing complete, cache saved");
        let _ = app_handle.emit("log-files-changed", ());
    }
}
