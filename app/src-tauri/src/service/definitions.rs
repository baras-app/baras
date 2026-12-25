use super::{CombatService, OverlayUpdate, ServiceHandle};
use crate::state::{MutexExt, SharedState};
use baras_engine::dsl::LoadedBoss;
use baras_engine::effects::{DefinitionSet, UserEffects};
use baras_engine::timers::TimerPreferences;
use baras_engine::{Effects, Encounters, TimerScope};
use baras_overlay::{NotesData, OverlayData};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{debug, error, info, warn};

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
    pub(super) fn build_area_index(app_handle: &AppHandle) -> baras_engine::dsl::AreaIndex {
        use baras_engine::dsl::build_area_index;

        let bundled_dir = crate::paths::bundled_encounters_dir(app_handle);

        let custom_dir = baras_core::paths::user_encounters_dir();

        // Once: cosmetic edits in custom timer copies become preferences, so timer fixes reach them
        if let (Some(bundled), Some(user), Some(prefs)) =
            (&bundled_dir, &custom_dir, baras_core::paths::timer_preferences_file())
        {
            Self::migrate_timer_preferences(bundled, user, &prefs);
        }

        let mut index = baras_engine::dsl::AreaIndex::new();

        if let Some(ref path) = bundled_dir
            && path.exists()
        {
            match build_area_index(path) {
                Ok(area_index) => index.extend(area_index),
                Err(e) => warn!(path = %path.display(), error = %e, "Failed to build bundled area index"),
            }
        }

        // Can override bundled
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

    /// On a blocking thread: whole-log reads must not hold an async worker, least of all while a
    /// cloud-only log downloads. One run at a time: a trigger during a run queues exactly one more pass.
    pub(super) fn spawn_area_indexer(
        shared: Arc<SharedState>,
        area_index: Arc<baras_engine::dsl::AreaIndex>,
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

    pub(super) fn encounters(&self, live: bool) -> Encounters {
        let area_index = Arc::clone(&self.area_index);
        let user_dir = baras_core::paths::user_encounters_dir();
        Encounters::loader(move |area_id| {
            baras_engine::dsl::load_area_definitions(&area_index, area_id, user_dir.as_deref())
        })
        .scope(if live { TimerScope::All } else { TimerScope::ForPhases })
    }

    /// None when they cannot be read
    pub(super) fn load_timer_preferences() -> Option<TimerPreferences> {
        let path = baras_core::paths::timer_preferences_file()?;
        TimerPreferences::load(&path)
            .inspect_err(|e| warn!(error = %e, "Failed to load timer preferences"))
            .ok()
    }

    /// Live only: opening an old log must not change the user's settings.
    pub(super) async fn apply_alacrity_preset(&self) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }
        let player = self
            .shared
            .read_session(|session| {
                let player = session.player().filter(|_| session.player_confirmed())?;
                Some((player.discipline_name.to_string(), player.name.to_string()))
            })
            .await
            .flatten();
        let Some((discipline, player)) = player else {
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
            Ok(Some(value)) => info!(value, %discipline, "Applied saved alacrity"),
            Err(e) => error!(error = %e, "Failed to save the alacrity preset"),
            Ok(None) => {}
        }
    }

    /// A history that cannot be read skips it whole. What it did is left in [`TIMER_PREFS_NOTICE`].
    fn migrate_timer_preferences(bundled: &std::path::Path, user: &std::path::Path, prefs: &std::path::Path) {
        use baras_engine::timers::history::{TIMER_HISTORY_FILE, TimerHistory};
        if user.join(baras_core::timer_prefs_migration::MARKER).exists() {
            return;
        }
        let history = match TimerHistory::load(&bundled.join(TIMER_HISTORY_FILE)) {
            Ok(history) => history,
            Err(e) => return warn!(error = %e, "Timer history unreadable, timer preference migration skipped"),
        };
        match baras_core::timer_prefs_migration::migrate_timer_preferences(bundled, user, prefs, &history, false) {
            Ok(report) if report.is_empty() => {}
            Ok(report) => {
                info!(?report, "Moved custom timer edits into preferences");
                if let Some(dir) = baras_core::paths::data_dir()
                    && let Ok(json) = serde_json::to_vec(&report)
                    && let Err(e) = baras_engine::atomic_write::write_atomic(&dir.join(TIMER_PREFS_NOTICE), &json)
                {
                    warn!(error = %e, "Failed to write the timer preference notice");
                }
            }
            Err(e) => warn!(error = %e, "Timer preference migration failed, files left as they were"),
        }
    }

    pub(super) fn init_icon_cache(app_handle: &AppHandle) -> Option<Arc<baras_overlay::icons::IconCache>> {
        use baras_overlay::icons::IconCache;

        debug!("Initializing icon cache");

        let icons_dir = app_handle
            .path()
            .resolve("icons", tauri::path::BaseDirectory::Resource)
            .ok()
            .filter(|p| p.exists())
            .unwrap_or_else(|| {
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

    /// Pre-delta architecture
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

    pub(super) fn load_effect_definitions(app_handle: &AppHandle) -> DefinitionSet {
        Self::cleanup_old_effects_dir();

        let bundled = load_bundled_effects(app_handle);
        let Some(path) = baras_core::paths::user_effects_file() else {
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
    pub(super) async fn reload_effect_definitions(&mut self) {
        self.definitions = Self::load_effect_definitions(&self.app_handle);

        let effects = Effects::definitions(self.definitions.clone());
        self.shared
            .with_session(|session| {
                // An old log has none
                if session.tracks_effects() {
                    session.set_effects(effects);
                }
            })
            .await;
    }

    pub(super) async fn reload_timer_definitions(&mut self) {
        self.shared.clear_definition_caches();
        self.area_index = Arc::new(Self::build_area_index(&self.app_handle));
        // Every edit of the preferences ends up here too
        self.shared.apply_engine_settings(Self::load_timer_preferences()).await;

        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return;
        };
        let mut session = session.write().await;
        // The new index, so a file created in the editor loads on its area's next entry. Only a live log tracks effects
        let encounters = self.encounters(session.tracks_effects());
        session.set_encounters(encounters);

        let area_id = session.area().map_or(0, |area| area.id);
        if let Some(bosses) = session.area_bosses(area_id) {
            self.send_notes_from_bosses(bosses);
        }
    }

    pub(super) fn send_notes_from_bosses(&self, bosses: &[LoadedBoss]) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }

        let notes = first_boss_notes(bosses).unwrap_or_default();
        self.overlay_tx.send(OverlayUpdate::Data(OverlayData::Notes(notes)));
    }
}

/// The notes overlay shows one boss at a time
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

/// Blocking: call from a blocking thread. Results merge into the shared cache rather than
/// replacing it, so a rekey, archive or restore that lands during the pass is kept.
fn index_log_areas(shared: &SharedState, area_index: &baras_engine::dsl::AreaIndex, app_handle: &AppHandle) {
    use baras_core::log_folder::{
        FileAreaIndex, LogAreaCache, SCAN_VERSION, default_cache_path, extract_areas_from_file,
    };
    use std::collections::HashSet;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    const NEWEST_FILE_SETTLE: Duration = Duration::from_secs(600);
    const SAVE_EVERY: usize = 25;

    let Some(cache_path) = default_cache_path() else {
        warn!("Could not determine area cache path");
        return;
    };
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

    let mut known_area_ids: HashSet<i64> = area_index.keys().copied().collect();
    if known_area_ids.is_empty() {
        debug!("No area definitions found, skipping area indexing");
        return;
    }
    // Warzones and arenas have no definitions but are content too
    known_area_ids.extend(baras_engine::game_data::pvp_area_ids());

    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);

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
