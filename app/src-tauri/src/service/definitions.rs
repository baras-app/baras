use super::{CombatService, OverlayUpdate, ServiceHandle, load_user_effects};
use baras_core::talent_picks::TalentPicks;
use baras_engine::dsl::LoadedBoss;
use baras_engine::effects::DefinitionSet;
use baras_engine::timers::TimerPreferences;
use baras_engine::{Effects, Encounters, Talents, TimerScope};
use baras_overlay::{NotesData, OverlayData};
use baras_types::{Class, Gear, TalentTree};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Manager};
use tracing::{debug, error, info, warn};

pub(crate) fn load_bundled_effects(app_handle: &AppHandle) -> DefinitionSet {
    let mut set = DefinitionSet::new();
    if let Some(dir) = crate::paths::bundled_effects_dir(app_handle) {
        set.add_from_dir(&dir);
    }
    set
}

/// Read once
pub(crate) fn talent_trees(app_handle: &AppHandle) -> &'static [TalentTree] {
    static TREES: OnceLock<Vec<TalentTree>> = OnceLock::new();
    TREES.get_or_init(|| {
        crate::paths::bundled_talents_dir(app_handle)
            .map(|dir| read_talent_trees(&dir))
            .unwrap_or_default()
    })
}

fn read_talent_trees(dir: &Path) -> Vec<TalentTree> {
    #[derive(serde::Deserialize)]
    struct TreeEntry {
        #[serde(flatten)]
        tree: TalentTree,
        /// Ids of the gear in the build we ship
        default_gear: Vec<String>,
    }
    #[derive(serde::Deserialize)]
    struct GearEntry {
        #[serde(flatten)]
        gear: Gear,
        /// Imperial ones. Empty = everyone
        #[serde(default)]
        classes: Vec<Class>,
    }
    /// The trees of a class, or `gear.toml`
    #[derive(serde::Deserialize)]
    struct TalentFile {
        #[serde(default, rename = "tree")]
        trees: Vec<TreeEntry>,
        #[serde(default)]
        gear: Vec<GearEntry>,
    }

    let (mut trees, mut gear) = (Vec::new(), Vec::new());
    for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let file = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| toml::from_str::<TalentFile>(&text).map_err(|e| e.to_string()));
        match file {
            Ok(file) => {
                trees.extend(file.trees);
                gear.extend(file.gear);
            }
            Err(e) => error!(file = ?path.file_name().unwrap_or_default(), error = %e, "Failed to load talent trees"),
        }
    }
    (trees.into_iter())
        .map(|TreeEntry { mut tree, default_gear }| {
            let class = tree.discipline.class();
            tree.gear = (gear.iter())
                .filter(|g| g.classes.is_empty() || g.classes.contains(&class))
                .map(|g| Gear {
                    is_default: default_gear.contains(&g.gear.id),
                    ..g.gear.clone()
                })
                .collect();
            tree
        })
        .collect()
}

/// Of every discipline with a tree: what the player picked, else the build we ship
pub(crate) fn picked_talents(trees: &[TalentTree], picks: &TalentPicks) -> Talents {
    let mut talents = Talents::default();
    for tree in trees {
        let picked = tree.resolve(&picks.get(tree.discipline));
        talents.insert(tree.discipline.mirror(), picked.clone());
        talents.insert(tree.discipline, picked);
    }
    talents
}

/// In the config dir after the timer preference migration changed something, until the notice shows
pub const TIMER_PREFS_NOTICE: &str = "timer_prefs_notice.json";

impl CombatService {
    pub(super) fn load_encounters(app_handle: &AppHandle) -> Encounters {
        let bundled = crate::paths::bundled_encounters_dir(app_handle);
        // Once: cosmetic edits in custom timer copies become preferences, so timer fixes reach them
        if let (Some(bundled), Some(user), Some(prefs)) = (
            &bundled,
            baras_core::paths::user_encounters_dir(),
            baras_core::paths::timer_preferences_file(),
        ) {
            Self::migrate_timer_preferences(bundled, &user, &prefs);
        }
        baras_core::definitions::encounters(bundled.as_deref())
    }

    pub(super) fn encounters(&self, live: bool) -> Encounters {
        let scope = if live { TimerScope::All } else { TimerScope::ForPhases };
        self.encounters.clone().with_scope(scope)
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

    pub(super) fn load_talents(app_handle: &AppHandle) -> Talents {
        let picks = baras_core::paths::talent_picks_file().map_or_else(TalentPicks::default, |path| {
            TalentPicks::load(&path)
                .inspect_err(|e| error!(error = %e, "Failed to load the picked talents"))
                .unwrap_or_default()
        });
        picked_talents(talent_trees(app_handle), &picks)
    }

    pub(super) fn load_effect_definitions(app_handle: &AppHandle) -> DefinitionSet {
        let bundled = load_bundled_effects(app_handle);
        let Some(path) = baras_core::paths::user_effects_file() else {
            return bundled;
        };
        match load_user_effects(&path, &bundled) {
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

        let effects = Effects::from_definitions(self.definitions.clone());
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
        self.encounters = Self::load_encounters(&self.app_handle);
        self.area_index = Arc::new(self.encounters.areas().clone());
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

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::GearSlot;

    #[test]
    fn shipped_builds_fill_every_gear_slot() {
        let trees = read_talent_trees(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/talents"));
        assert_eq!(trees.len(), 24);
        for tree in &trees {
            for slot in GearSlot::ALL {
                let worn = tree.gear.iter().filter(|g| g.is_default && g.slot == slot).count();
                assert_eq!(worn, slot.limit(), "{:?} {slot:?}", tree.discipline);
            }
        }
    }
}
