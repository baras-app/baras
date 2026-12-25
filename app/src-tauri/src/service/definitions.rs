use super::{CombatService, OverlayUpdate, ServiceHandle};
use baras_engine::dsl::LoadedBoss;
use baras_engine::effects::{DefinitionSet, UserEffects};
use baras_engine::timers::TimerPreferences;
use baras_engine::{Effects, Encounters, TimerScope};
use baras_overlay::{NotesData, OverlayData};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};
use tracing::{debug, error, info, warn};

pub(crate) fn load_bundled_effects(app_handle: &AppHandle) -> DefinitionSet {
    let mut set = DefinitionSet::new();
    if let Some(dir) = crate::paths::bundled_effects_dir(app_handle) {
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

    pub(super) fn load_effect_definitions(app_handle: &AppHandle) -> DefinitionSet {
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
