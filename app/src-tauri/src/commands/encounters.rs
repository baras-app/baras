//! Unified Encounter Definition CRUD
//!
//! Single module for managing all encounter definition items (timers, phases,
//! counters, challenges, entities) with enum dispatch instead of duplicated commands.
//!
//! Architecture:
//! - Bundled definitions in app resources (read-only)
//! - User customizations in ~/.config/baras/definitions/encounters/*_custom.toml
//! - Timer preferences (enabled/color/audio) stored separately

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

use baras_core::boss::{
    AreaType, BossEncounterDefinition, BossTimerDefinition, BossWithPath, ChallengeDefinition, CounterDefinition,
    EntityDefinition, PhaseDefinition, find_custom_file, is_bare_boss_entry, load_area_config, load_bosses_for_edit,
    load_bosses_from_file, load_bosses_with_custom, load_bosses_with_custom_legacy, load_bosses_with_paths,
    merge_boss_definition, opted_out_edit_target, save_bosses_to_file, save_bosses_to_file_with_area,
};
use baras_core::timers::history::{TIMER_HISTORY_FILE, TimerHistory};
use baras_core::timers::{TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key};

use crate::service::ServiceHandle;
use tracing::debug;

// ═══════════════════════════════════════════════════════════════════════════════
// Core Types
// ═══════════════════════════════════════════════════════════════════════════════

/// Serializable response type for BossWithPath (core type uses PathBuf)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossWithPathResponse {
    pub boss: BossEncounterDefinition,
    pub file_path: String,
    pub category: String,
    /// The boss ships with the app: it can be disabled but not deleted
    #[serde(default)]
    pub is_builtin: bool,
    /// Timer IDs that exist in the bundled (shipped) definition, unmodified.
    #[serde(default)]
    pub builtin_timer_ids: Vec<String>,
    /// Timer IDs that exist in the bundled definition but have a structural edit by the user
    /// (pinned to the user's copy)
    #[serde(default)]
    pub modified_timer_ids: Vec<String>,
    /// Per timer ID: the cosmetic fields the player set as preferences (`COSMETIC_FIELDS` names)
    #[serde(default)]
    pub timer_pref_fields: std::collections::HashMap<String, Vec<String>>,
    /// Phase IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_phase_ids: Vec<String>,
    /// Phase IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_phase_ids: Vec<String>,
    /// Counter IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_counter_ids: Vec<String>,
    /// Counter IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_counter_ids: Vec<String>,
    /// Challenge IDs that exist in the bundled definition, unmodified.
    #[serde(default)]
    pub builtin_challenge_ids: Vec<String>,
    /// Challenge IDs that exist in the bundled definition but have been modified by the user.
    #[serde(default)]
    pub modified_challenge_ids: Vec<String>,
}

impl From<BossWithPath> for BossWithPathResponse {
    fn from(bwp: BossWithPath) -> Self {
        Self {
            boss: bwp.boss,
            file_path: bwp.file_path.to_string_lossy().to_string(),
            category: bwp.category,
            is_builtin: false,
            builtin_timer_ids: Vec::new(),
            modified_timer_ids: Vec::new(),
            timer_pref_fields: Default::default(),
            builtin_phase_ids: Vec::new(),
            modified_phase_ids: Vec::new(),
            builtin_counter_ids: Vec::new(),
            modified_counter_ids: Vec::new(),
            builtin_challenge_ids: Vec::new(),
            modified_challenge_ids: Vec::new(),
        }
    }
}

/// Unified wrapper for all encounter definition item types.
/// Uses serde tag for frontend serialization.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "item_type", rename_all = "snake_case")]
pub enum EncounterItem {
    Timer(BossTimerDefinition),
    Phase(PhaseDefinition),
    Counter(CounterDefinition),
    Challenge(ChallengeDefinition),
    Entity(EntityDefinition),
}

impl EncounterItem {
    /// Get the unique identifier for this item.
    /// Most types use `id` field, Entity uses `name`.
    pub fn id(&self) -> &str {
        match self {
            Self::Timer(t) => &t.id,
            Self::Phase(p) => &p.id,
            Self::Counter(c) => &c.id,
            Self::Challenge(c) => &c.id,
            Self::Entity(e) => &e.name,
        }
    }

    /// The `item_type` tag, also the snippet's table name
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Timer(_) => "timer",
            Self::Phase(_) => "phase",
            Self::Counter(_) => "counter",
            Self::Challenge(_) => "challenge",
            Self::Entity(_) => "entity",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tauri Path Helpers (only Tauri-specific logic lives here)
// ═══════════════════════════════════════════════════════════════════════════════

pub(crate) fn get_user_encounters_dir() -> Option<PathBuf> {
    baras_core::paths::definitions_dir().map(|p| p.join("encounters"))
}

pub(crate) fn get_bundled_encounters_dir(app_handle: &AppHandle) -> Option<PathBuf> {
    app_handle
        .path()
        .resolve("definitions/encounters", tauri::path::BaseDirectory::Resource)
        .ok()
}

pub(crate) fn ensure_user_dir() -> Result<PathBuf, String> {
    let dir = get_user_encounters_dir().ok_or("Could not determine user config directory")?;
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create dir: {}", e))?;
    }
    Ok(dir)
}

/// Load all bosses from bundled + user directories with custom overlays merged.
pub(super) fn load_all_bosses(app_handle: &AppHandle) -> Result<Vec<BossWithPath>, String> {
    let bundled_dir = get_bundled_encounters_dir(app_handle).ok_or("Could not find bundled encounter definitions")?;
    let user_dir = ensure_user_dir()?;

    // Load bundled with custom overlays merged (uses loader.rs)
    let mut results = load_bosses_with_paths(&bundled_dir)?;

    // Pass 1: Merge custom overlays into existing bundled bosses.
    // Also discover which custom overlay files exist (deduplicated) and remember
    // the bundled file_path + category so we can attribute new bosses correctly.
    let mut custom_overlay_sources: Vec<(PathBuf, PathBuf, String)> = Vec::new(); // (custom_path, bundled_path, category)
    let mut seen_custom_files = std::collections::HashSet::new();

    for bwp in &mut results {
        if let Some(custom_path) = find_custom_file(&bwp.file_path, &user_dir) {
            if seen_custom_files.insert(custom_path.clone()) {
                custom_overlay_sources.push((custom_path.clone(), bwp.file_path.clone(), bwp.category.clone()));
            }

            if let Ok(custom_bosses) = load_bosses_from_file(&custom_path) {
                for custom in custom_bosses {
                    if custom.id == bwp.boss.id {
                        merge_boss_definition(&mut bwp.boss, custom);
                    }
                }
            }
        }
    }

    // Pass 2: Append new bosses from custom overlay files that don't exist in bundled.
    // Use the bundled file_path so get_custom_path_if_bundled correctly routes saves
    // back to the _custom.toml overlay.
    let bundled_ids: std::collections::HashSet<String> = results.iter().map(|b| b.boss.id.clone()).collect();

    for (custom_path, bundled_path, category) in &custom_overlay_sources {
        if let Ok(custom_bosses) = load_bosses_from_file(custom_path) {
            for boss in custom_bosses {
                if !bundled_ids.contains(&boss.id) {
                    results.push(BossWithPath {
                        boss,
                        file_path: bundled_path.clone(),
                        category: category.clone(),
                    });
                }
            }
        }
    }

    // Add user-only files (not _custom.toml, no bundled counterpart)
    if user_dir.exists() {
        for bwp in load_bosses_with_paths(&user_dir)? {
            let filename = bwp.file_path.file_name().unwrap_or_default().to_string_lossy();
            if filename.ends_with("_custom.toml") {
                continue;
            }
            // Check if this has a bundled counterpart
            if let Ok(rel) = bwp.file_path.strip_prefix(&user_dir)
                && bundled_dir.join(rel).exists()
            {
                continue;
            }
            results.push(bwp);
        }
    }

    Ok(results)
}

/// Check if file is bundled. Returns Some(custom_path) if so.
/// Dynamic boss timers are off: the editor shows and edits the bosses as they were before them
fn opted_out(service: &ServiceHandle) -> bool {
    !service.shared.dynamic_timers.load(std::sync::atomic::Ordering::Relaxed)
}

/// The custom file an edit to `boss_id` is saved in, None for a user file. Opted out, edits to a
/// reworked boss go to its legacy custom file so they never land on the new timers
fn custom_target(file_path: &Path, app_handle: &AppHandle, boss_id: &str, legacy: bool) -> Option<PathBuf> {
    let custom = get_custom_path_if_bundled(file_path, app_handle)?;
    Some(match legacy {
        true => opted_out_edit_target(file_path, custom, boss_id),
        false => custom,
    })
}

fn get_custom_path_if_bundled(file_path: &Path, app_handle: &AppHandle) -> Option<PathBuf> {
    let bundled_dir = get_bundled_encounters_dir(app_handle)?;
    let user_dir = get_user_encounters_dir()?;

    let canonical_file = file_path.canonicalize().unwrap_or_else(|_| file_path.to_path_buf());
    let canonical_bundled = bundled_dir.canonicalize().unwrap_or_else(|_| bundled_dir.clone());

    if canonical_file.starts_with(&canonical_bundled) {
        // Build custom path: user_dir/relative_path/stem_custom.toml
        let relative = file_path.strip_prefix(&bundled_dir).ok()?;
        let stem = file_path.file_stem()?.to_string_lossy();
        let custom_name = format!("{}_custom.toml", stem);
        let custom_path = if let Some(parent) = relative.parent() {
            user_dir.join(parent).join(custom_name)
        } else {
            user_dir.join(custom_name)
        };
        Some(custom_path)
    } else {
        None
    }
}

/// Convert frontend role strings to preference format.
/// All 3 roles present → None (all roles, no preference override).
/// Subset → Some(vec of matched roles).
fn roles_from_strings(roles: &[String]) -> Option<Vec<baras_core::game_data::Role>> {
    use baras_core::game_data::Role;
    let parsed: Vec<Role> = roles
        .iter()
        .filter_map(|s| match s.as_str() {
            "Tank" => Some(Role::Tank),
            "Healer" => Some(Role::Healer),
            "Dps" => Some(Role::Dps),
            _ => None,
        })
        .collect();
    if parsed.len() >= 3 {
        None // All roles = no override
    } else {
        Some(parsed)
    }
}

fn generate_dsl_id(boss_id: &str, name: &str) -> String {
    let name_part: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    format!("{}_{}", boss_id, name_part)
}

/// Refuse a timer edit that would let a dynamic timer (one with a Follow ability) feed other timers:
/// the loader rejects such a file, which would hide every edit in it
fn ensure_dynamic_timers_valid(
    file_path: &Path,
    boss_id: &str,
    item: &EncounterItem,
    legacy: bool,
) -> Result<(), String> {
    let EncounterItem::Timer(timer) = item else {
        return Ok(());
    };
    let user_dir = get_user_encounters_dir();
    let Some(mut boss) = load_bosses_with_custom_legacy(file_path, user_dir.as_deref(), legacy)?
        .into_iter()
        .find(|b| b.id == boss_id)
    else {
        return Ok(());
    };
    match boss.timers.iter_mut().find(|t| t.id == timer.id) {
        Some(existing) => *existing = timer.clone(),
        None => boss.timers.push(timer.clone()),
    }
    match boss.dynamic_timer_conflicts().first() {
        Some(id) => Err(format!(
            "Not saved: timer '{id}' follows an ability (Dynamic Timers Beta), so it cannot start, cancel or chain to other timers, and no timer can react to it. Clear its Follow ability or remove the link."
        )),
        None => Ok(()),
    }
}

/// Load bosses from a single file with custom overlays merged; `legacy` shows the bosses as they
/// were before dynamic boss timers (the user opted out)
fn load_file_with_custom(file_path: &Path, legacy: bool) -> Result<Vec<BossWithPath>, String> {
    let user_dir = get_user_encounters_dir();
    debug!(file_path = ?file_path, user_dir = ?user_dir, "load_file_with_custom");

    let mut bosses = load_bosses_with_custom_legacy(file_path, user_dir.as_deref(), legacy)?;
    debug!(count = bosses.len(), "Loaded boss definitions");
    for boss in &bosses {
        debug!(
            name = %boss.name,
            id = %boss.id,
            timer_count = boss.timers.len(),
            "Boss loaded"
        );
    }

    // Rebuild indexes after merge
    for boss in &mut bosses {
        boss.build_indexes();
    }

    // Get category from area config (same as old timers.rs logic)
    let category = load_area_config(file_path)
        .ok()
        .flatten()
        .map(|a| a.area_type.to_category())
        .unwrap_or(AreaType::OpenWorld.to_category())
        .to_string();

    Ok(bosses
        .into_iter()
        .map(|boss| BossWithPath {
            boss,
            file_path: file_path.to_path_buf(),
            category: category.clone(),
        })
        .collect())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Generic Item Operations
// ═══════════════════════════════════════════════════════════════════════════════

/// Check if an item exists in a custom overlay file by type and ID.
fn item_exists_in_custom_by_type(custom_path: &Path, boss_id: &str, item_type: &str, item_id: &str) -> bool {
    if !custom_path.exists() {
        return false;
    }

    load_bosses_from_file(custom_path)
        .ok()
        .map(|bosses| {
            bosses.iter().any(|b| {
                b.id == boss_id
                    && match item_type {
                        "timer" => b.timers.iter().any(|t| t.id == item_id),
                        "phase" => b.phases.iter().any(|p| p.id == item_id),
                        "counter" => b.counters.iter().any(|c| c.id == item_id),
                        "challenge" => b.challenges.iter().any(|c| c.id == item_id),
                        "entity" => b.entities.iter().any(|e| e.name == item_id),
                        _ => false,
                    }
            })
        })
        .unwrap_or(false)
}

/// Delete an item from a custom overlay file.
fn delete_item_from_custom(custom_path: &Path, boss_id: &str, item_type: &str, item_id: &str) -> Result<(), String> {
    let mut bosses = load_bosses_for_edit(custom_path)?;

    for boss in &mut bosses {
        if boss.id == boss_id {
            match item_type {
                "timer" => boss.timers.retain(|t| t.id != item_id),
                "phase" => boss.phases.retain(|p| p.id != item_id),
                "counter" => boss.counters.retain(|c| c.id != item_id),
                "challenge" => boss.challenges.retain(|c| c.id != item_id),
                "entity" => boss.entities.retain(|e| e.name != item_id),
                _ => return Err(format!("Unknown item type: {}", item_type)),
            }
        }
    }

    // Drop the edited boss's entry once nothing is left in it; other entries are never touched
    bosses.retain(|b| b.id != boss_id || !is_bare_boss_entry(b));

    // The file goes only when this delete removed its last custom entry
    if bosses.is_empty() {
        std::fs::remove_file(custom_path).map_err(|e| format!("Failed to delete empty custom file: {}", e))?;
    } else {
        save_bosses_to_file(&bosses, custom_path)?;
    }

    Ok(())
}

/// Save an item to a custom overlay file (upsert).
///
/// Pref fields (enabled / audio.enabled / roles and the cosmetic fields for bundled
/// timers, enabled for phases/counters) belong in `timer_preferences.toml`, not the
/// definition. Before writing, pref fields are reset to bundled values so
/// `_custom.toml` only stores real definition changes. If the item ends up
/// byte-equal to bundled, it's removed from `_custom.toml` instead of upserted.
fn save_item_to_custom_file(
    custom_path: &Path,
    bundled_path: &Path,
    boss_id: &str,
    item: &EncounterItem,
    legacy: bool,
) -> Result<(), String> {
    // Find the bundled counterpart for this item, if any (the legacy boss when opted out)
    let bundled_boss = load_bosses_with_custom_legacy(bundled_path, None, legacy)
        .ok()
        .and_then(|bs| bs.into_iter().find(|b| b.id == boss_id));

    // Strip pref fields by copying bundled values onto the to-be-saved item.
    let item_for_save: EncounterItem = match item {
        EncounterItem::Timer(t) => {
            let mut t = t.clone();
            let bundled = bundled_boss
                .as_ref()
                .and_then(|b| b.timers.iter().find(|x| x.id == t.id));
            if let Some(b) = bundled {
                // cosmetic fields, enabled, audio on/off and roles are preferences
                baras_core::timers::reset_cosmetic(&mut t, b);
            } else {
                // Custom-only timer — roles still belong in prefs.
                t.roles = vec![];
            }
            EncounterItem::Timer(t)
        }
        EncounterItem::Phase(p) => {
            let mut p = p.clone();
            if let Some(b) = bundled_boss
                .as_ref()
                .and_then(|b| b.phases.iter().find(|x| x.id == p.id))
            {
                p.enabled = b.enabled;
            }
            EncounterItem::Phase(p)
        }
        EncounterItem::Counter(c) => {
            let mut c = c.clone();
            if let Some(b) = bundled_boss
                .as_ref()
                .and_then(|b| b.counters.iter().find(|x| x.id == c.id))
            {
                c.enabled = b.enabled;
            }
            EncounterItem::Counter(c)
        }
        EncounterItem::Challenge(c) => EncounterItem::Challenge(c.clone()),
        EncounterItem::Entity(e) => EncounterItem::Entity(e.clone()),
    };

    // If the cleaned item equals bundled, drop from custom file instead of writing.
    let matches_bundled = match (&item_for_save, bundled_boss.as_ref()) {
        (EncounterItem::Timer(t), Some(b)) => b.timers.iter().any(|x| x == t),
        (EncounterItem::Phase(p), Some(b)) => b.phases.iter().any(|x| x == p),
        (EncounterItem::Counter(c), Some(b)) => b.counters.iter().any(|x| x == c),
        (EncounterItem::Challenge(c), Some(b)) => b.challenges.iter().any(|x| x == c),
        (EncounterItem::Entity(_), _) => false,
        _ => false,
    };
    if matches_bundled {
        let item_type = match item_for_save {
            EncounterItem::Timer(_) => "timer",
            EncounterItem::Phase(_) => "phase",
            EncounterItem::Counter(_) => "counter",
            EncounterItem::Challenge(_) => "challenge",
            EncounterItem::Entity(_) => "entity",
        };
        if custom_path.exists() && item_exists_in_custom_by_type(custom_path, boss_id, item_type, item.id()) {
            return delete_item_from_custom(custom_path, boss_id, item_type, item.id());
        }
        return Ok(());
    }

    let mut bosses = load_bosses_for_edit(custom_path)?;

    // Create temp boss with just this item
    let mut temp = BossEncounterDefinition {
        id: boss_id.to_string(),
        ..Default::default()
    };
    match item_for_save {
        EncounterItem::Timer(t) => temp.timers.push(t),
        EncounterItem::Phase(p) => temp.phases.push(p),
        EncounterItem::Counter(c) => temp.counters.push(c),
        EncounterItem::Challenge(c) => temp.challenges.push(c),
        EncounterItem::Entity(e) => temp.entities.push(e),
    }

    // Merge into existing boss or add new
    if let Some(boss) = bosses.iter_mut().find(|b| b.id == boss_id) {
        merge_boss_definition(boss, temp);
    } else {
        bosses.push(temp);
    }

    if let Some(parent) = custom_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    save_bosses_to_file(&bosses, custom_path)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Timer Preferences
// ═══════════════════════════════════════════════════════════════════════════════

fn timer_preferences_path() -> Option<PathBuf> {
    baras_core::paths::data_dir().map(|p| p.join("timer_preferences.toml"))
}

pub(super) fn load_timer_preferences() -> TimerPreferences {
    timer_preferences_path()
        .and_then(|p| TimerPreferences::load(&p).ok())
        .unwrap_or_default()
}

pub(super) fn save_timer_preferences(prefs: &TimerPreferences) -> Result<(), String> {
    let path = timer_preferences_path().ok_or("Could not determine preferences path")?;
    prefs.save(&path).map_err(|e| e.to_string())
}

/// Returns true if two timers differ only in user-preference fields (enabled,
/// audio.enabled, roles and the cosmetic fields). These are stored in
/// `timer_preferences.toml` rather than the encounter definition, so they
/// don't pin the timer ("modified") against the bundled original.
fn timer_eq_ignoring_prefs(a: &BossTimerDefinition, b: &BossTimerDefinition) -> bool {
    let mut a_norm = a.clone();
    baras_core::timers::reset_cosmetic(&mut a_norm, b);
    a_norm == *b
}

/// The shipped version of a timer (the legacy one when opted out); none for the player's own files
fn bundled_timer(
    app_handle: &AppHandle,
    file_path: &Path,
    boss_id: &str,
    timer_id: &str,
    legacy: bool,
) -> Option<BossTimerDefinition> {
    get_custom_path_if_bundled(file_path, app_handle)?;
    load_bosses_with_custom_legacy(file_path, None, legacy)
        .ok()?
        .into_iter()
        .find(|b| b.id == boss_id)?
        .timers
        .into_iter()
        .find(|t| t.id == timer_id)
}

/// Returns true if two phases differ only in user-preference fields (enabled).
fn phase_eq_ignoring_prefs(a: &PhaseDefinition, b: &PhaseDefinition) -> bool {
    let mut a_norm = a.clone();
    a_norm.enabled = b.enabled;
    a_norm == *b
}

/// Returns true if two counters differ only in user-preference fields (enabled).
fn counter_eq_ignoring_prefs(a: &CounterDefinition, b: &CounterDefinition) -> bool {
    let mut a_norm = a.clone();
    a_norm.enabled = b.enabled;
    a_norm == *b
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tauri Commands
// ═══════════════════════════════════════════════════════════════════════════════

/// Get bosses for an area file with timer preferences merged.
#[tauri::command]
pub async fn fetch_area_bosses(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    file_path: String,
) -> Result<Vec<BossWithPathResponse>, String> {
    let path = PathBuf::from(&file_path);

    debug!(file_path = %file_path, path_exists = path.exists(), "fetch_area_bosses called");

    if !path.exists() {
        return Err(format!("File not found: {}", file_path));
    }

    let legacy = opted_out(&service);
    // Load the original bundled definitions (before custom merge) so the UI can
    // distinguish: built-in (unmodified), modified (built-in but changed), custom (new).
    // We store full definitions to compare against the merged result.
    let (bundled_timers, bundled_phases, bundled_counters, bundled_challenges): (
        std::collections::HashMap<String, Vec<BossTimerDefinition>>,
        std::collections::HashMap<String, Vec<PhaseDefinition>>,
        std::collections::HashMap<String, Vec<CounterDefinition>>,
        std::collections::HashMap<String, Vec<ChallengeDefinition>>,
    ) = if get_custom_path_if_bundled(&path, &app_handle).is_some() {
        let originals = load_bosses_with_custom_legacy(&path, None, legacy).unwrap_or_default();
        let timers = originals.iter().map(|b| (b.id.clone(), b.timers.clone())).collect();
        let phases = originals.iter().map(|b| (b.id.clone(), b.phases.clone())).collect();
        let counters = originals.iter().map(|b| (b.id.clone(), b.counters.clone())).collect();
        let challenges = originals.iter().map(|b| (b.id.clone(), b.challenges.clone())).collect();
        (timers, phases, counters, challenges)
    } else {
        (
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        )
    };

    let mut bosses = load_file_with_custom(&path, legacy)?;
    debug!(count = bosses.len(), "Loaded bosses for area");

    let prefs = load_timer_preferences();

    // Merge user preferences into timers, phases, and counters.
    // Track timer IDs that have an explicit roles preference so we don't
    // overwrite an intentional "hidden for all roles" (empty vec) with the
    // default "all roles visible" normalization later.
    let mut has_roles_pref: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pref_fields: std::collections::HashMap<String, std::collections::HashMap<String, Vec<&'static str>>> =
        std::collections::HashMap::new();
    for bwp in &mut bosses {
        for timer in &mut bwp.boss.timers {
            let key = boss_timer_key(&bwp.boss.area_name, &bwp.boss.name, &timer.id);
            if let Some(p) = prefs.get(&key) {
                if let Some(v) = p.enabled {
                    timer.enabled = v;
                }
                if let Some(v) = p.audio_enabled {
                    timer.audio.enabled = v;
                }
                if let Some(ref roles) = p.roles {
                    timer.roles = roles.iter().map(|r| format!("{r:?}")).collect();
                    has_roles_pref.insert(timer.id.clone());
                }
                p.apply_to(timer);
                let fields = p.cosmetic_fields();
                if !fields.is_empty() {
                    pref_fields
                        .entry(bwp.boss.id.clone())
                        .or_default()
                        .insert(timer.id.clone(), fields);
                }
            }
        }
        for phase in &mut bwp.boss.phases {
            let key = boss_phase_key(&bwp.boss.area_name, &bwp.boss.name, &phase.id);
            if let Some(p) = prefs.get_phase(&key)
                && let Some(v) = p.enabled
            {
                phase.enabled = v;
            }
        }
        for counter in &mut bwp.boss.counters {
            let key = boss_counter_key(&bwp.boss.area_name, &bwp.boss.name, &counter.id);
            if let Some(p) = prefs.get_counter(&key)
                && let Some(v) = p.enabled
            {
                counter.enabled = v;
            }
        }
    }

    // Classify each item: built-in (unchanged), modified (built-in but edited), or custom (new)
    Ok(bosses
        .into_iter()
        .map(|mut bwp| {
            let mut builtin_timer_ids = Vec::new();
            let mut modified_timer_ids = Vec::new();
            let mut builtin_phase_ids = Vec::new();
            let mut modified_phase_ids = Vec::new();
            let mut builtin_counter_ids = Vec::new();
            let mut modified_counter_ids = Vec::new();
            let mut builtin_challenge_ids: Vec<String> = Vec::new();
            let mut modified_challenge_ids: Vec<String> = Vec::new();

            if let Some(original_timers) = bundled_timers.get(&bwp.boss.id) {
                for timer in &bwp.boss.timers {
                    if let Some(original) = original_timers.iter().find(|t| t.id == timer.id) {
                        if timer_eq_ignoring_prefs(original, timer) {
                            builtin_timer_ids.push(timer.id.clone());
                        } else {
                            modified_timer_ids.push(timer.id.clone());
                        }
                    }
                }
            }

            if let Some(original_phases) = bundled_phases.get(&bwp.boss.id) {
                for phase in &bwp.boss.phases {
                    if let Some(original) = original_phases.iter().find(|p| p.id == phase.id) {
                        if phase_eq_ignoring_prefs(original, phase) {
                            builtin_phase_ids.push(phase.id.clone());
                        } else {
                            modified_phase_ids.push(phase.id.clone());
                        }
                    }
                }
            }

            if let Some(original_counters) = bundled_counters.get(&bwp.boss.id) {
                for counter in &bwp.boss.counters {
                    if let Some(original) = original_counters.iter().find(|c| c.id == counter.id) {
                        if counter_eq_ignoring_prefs(original, counter) {
                            builtin_counter_ids.push(counter.id.clone());
                        } else {
                            modified_counter_ids.push(counter.id.clone());
                        }
                    }
                }
            }

            if let Some(original_challenges) = bundled_challenges.get(&bwp.boss.id) {
                for challenge in &bwp.boss.challenges {
                    if let Some(original) = original_challenges.iter().find(|c| c.id == challenge.id) {
                        if *original == *challenge {
                            builtin_challenge_ids.push(challenge.id.clone());
                        } else {
                            modified_challenge_ids.push(challenge.id.clone());
                        }
                    }
                }
            }

            // Populate roles for frontend (after comparison so it doesn't affect modified detection)
            // Only default to all roles when the user has NOT set an explicit role preference.
            // An explicit empty roles preference means "hidden for all roles".
            for timer in &mut bwp.boss.timers {
                if timer.roles.is_empty() && !has_roles_pref.contains(&timer.id) {
                    timer.roles = vec!["Tank".into(), "Healer".into(), "Dps".into()];
                }
            }

            let is_builtin = bundled_timers.contains_key(&bwp.boss.id);
            let timer_pref_fields = pref_fields.remove(&bwp.boss.id).unwrap_or_default();
            let mut resp = BossWithPathResponse::from(bwp);
            resp.timer_pref_fields = timer_pref_fields
                .into_iter()
                .map(|(id, f)| (id, f.into_iter().map(String::from).collect()))
                .collect();
            resp.is_builtin = is_builtin;
            resp.builtin_timer_ids = builtin_timer_ids;
            resp.modified_timer_ids = modified_timer_ids;
            resp.builtin_phase_ids = builtin_phase_ids;
            resp.modified_phase_ids = modified_phase_ids;
            resp.builtin_counter_ids = builtin_counter_ids;
            resp.modified_counter_ids = modified_counter_ids;
            resp.builtin_challenge_ids = builtin_challenge_ids;
            resp.modified_challenge_ids = modified_challenge_ids;
            resp
        })
        .collect())
}

/// Create a new encounter item.
#[tauri::command]
pub async fn create_encounter_item(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    mut item: EncounterItem,
) -> Result<EncounterItem, String> {
    let file_path_buf = PathBuf::from(&file_path);
    let mut bosses = load_all_bosses(&app_handle)?;

    // Find the target boss
    let boss_with_path = bosses
        .iter_mut()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    // Generate ID if empty and add to collection
    match &mut item {
        EncounterItem::Timer(t) => {
            if t.id.is_empty() {
                t.id = generate_dsl_id(&boss_id, &t.name);
            }
            if boss_with_path.boss.timers.iter().any(|x| x.id == t.id) {
                return Err(format!("Timer '{}' already exists", t.id));
            }
            boss_with_path.boss.timers.push(t.clone());
        }
        EncounterItem::Phase(p) => {
            if p.id.is_empty() {
                p.id = generate_dsl_id(&boss_id, &p.name);
            }
            if boss_with_path.boss.phases.iter().any(|x| x.id == p.id) {
                return Err(format!("Phase '{}' already exists", p.id));
            }
            boss_with_path.boss.phases.push(p.clone());
        }
        EncounterItem::Counter(c) => {
            if c.id.is_empty() {
                c.id = generate_dsl_id(&boss_id, &c.name);
            }
            if boss_with_path.boss.counters.iter().any(|x| x.id == c.id) {
                return Err(format!("Counter '{}' already exists", c.id));
            }
            boss_with_path.boss.counters.push(c.clone());
        }
        EncounterItem::Challenge(c) => {
            if c.id.is_empty() {
                c.id = generate_dsl_id(&boss_id, &c.name);
            }
            if boss_with_path.boss.challenges.iter().any(|x| x.id == c.id) {
                return Err(format!("Challenge '{}' already exists", c.id));
            }
            boss_with_path.boss.challenges.push(c.clone());
        }
        EncounterItem::Entity(e) => {
            if boss_with_path.boss.entities.iter().any(|x| x.name == e.name) {
                return Err(format!("Entity '{}' already exists", e.name));
            }
            boss_with_path.boss.entities.push(e.clone());
        }
    }

    let legacy = opted_out(&service);
    ensure_dynamic_timers_valid(&file_path_buf, &boss_id, &item, legacy)?;

    // Save to appropriate file
    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        save_item_to_custom_file(&custom_path, &file_path_buf, &boss_id, &item, legacy)?;
    } else {
        let file_bosses: Vec<_> = bosses
            .iter()
            .filter(|b| b.file_path == file_path_buf)
            .map(|b| b.boss.clone())
            .collect();
        save_bosses_to_file(&file_bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(item)
}

/// Update an existing encounter item.
#[tauri::command]
pub async fn update_encounter_item(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    item: EncounterItem,
    original_id: Option<String>, // For entity rename (name is the ID)
) -> Result<EncounterItem, String> {
    let file_path_buf = PathBuf::from(&file_path);
    let bosses = load_all_bosses(&app_handle)?;

    // Find the boss
    let boss_with_path = bosses
        .iter()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    let item_id = original_id.as_deref().unwrap_or_else(|| item.id());

    // Save preference fields for timers, phases, and counters
    match &item {
        EncounterItem::Timer(t) => {
            let mut prefs = load_timer_preferences();
            let key = boss_timer_key(&boss_with_path.boss.area_name, &boss_with_path.boss.name, &t.id);
            prefs.update_enabled(&key, t.enabled);
            prefs.update_audio_enabled(&key, t.audio.enabled);
            // Convert roles: all 3 present → None (default), otherwise Some(filtered).
            // A definition with default roles needs an explicit "all roles" pref to widen it.
            let has_default_roles = boss_with_path
                .boss
                .timers
                .iter()
                .any(|x| x.id == item_id && !x.roles.is_empty());
            let roles_option = roles_from_strings(&t.roles).or_else(|| {
                use baras_core::game_data::Role;
                has_default_roles.then(|| vec![Role::Tank, Role::Healer, Role::Dps])
            });
            prefs.update_roles(&key, roles_option);
            let base = bundled_timer(&app_handle, &file_path_buf, &boss_id, &t.id, opted_out(&service));
            super::timer_prefs_edit::apply_timer_edit_prefs(&mut prefs, &key, base.as_ref(), t);
            save_timer_preferences(&prefs)?;
            super::timer_prefs_edit::push_to_session(&service, prefs).await;
        }
        EncounterItem::Phase(p) => {
            let mut prefs = load_timer_preferences();
            let key = boss_phase_key(&boss_with_path.boss.area_name, &boss_with_path.boss.name, &p.id);
            prefs.update_phase_enabled(&key, p.enabled);
            save_timer_preferences(&prefs)?;
        }
        EncounterItem::Counter(c) => {
            let mut prefs = load_timer_preferences();
            let key = boss_counter_key(&boss_with_path.boss.area_name, &boss_with_path.boss.name, &c.id);
            prefs.update_counter_enabled(&key, c.enabled);
            save_timer_preferences(&prefs)?;
        }
        _ => {}
    }

    let legacy = opted_out(&service);
    ensure_dynamic_timers_valid(&file_path_buf, &boss_id, &item, legacy)?;

    // Save definition changes
    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        save_item_to_custom_file(&custom_path, &file_path_buf, &boss_id, &item, legacy)?;
    } else {
        let mut bosses = load_all_bosses(&app_handle)?;
        let boss = bosses
            .iter_mut()
            .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        match &item {
            EncounterItem::Timer(t) => {
                if let Some(existing) = boss.boss.timers.iter_mut().find(|x| x.id == item_id) {
                    let mut t_for_save = t.clone();
                    t_for_save.roles = vec![]; // roles are stored in preferences, not definitions
                    *existing = t_for_save;
                }
            }
            EncounterItem::Phase(p) => {
                if let Some(existing) = boss.boss.phases.iter_mut().find(|x| x.id == item_id) {
                    *existing = p.clone();
                }
            }
            EncounterItem::Counter(c) => {
                if let Some(existing) = boss.boss.counters.iter_mut().find(|x| x.id == item_id) {
                    *existing = c.clone();
                }
            }
            EncounterItem::Challenge(c) => {
                if let Some(existing) = boss.boss.challenges.iter_mut().find(|x| x.id == item_id) {
                    *existing = c.clone();
                }
            }
            EncounterItem::Entity(e) => {
                if let Some(existing) = boss.boss.entities.iter_mut().find(|x| x.name == item_id) {
                    *existing = e.clone();
                }
            }
        }

        let file_bosses: Vec<_> = bosses
            .iter()
            .filter(|b| b.file_path == file_path_buf)
            .map(|b| b.boss.clone())
            .collect();
        save_bosses_to_file(&file_bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(item)
}

/// Bulk-set roles (visibility) for all timers of a boss.
#[tauri::command]
pub async fn set_all_timer_roles(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    roles: Vec<String>,
) -> Result<(), String> {
    let file_path_buf = PathBuf::from(&file_path);
    let bosses = load_all_bosses(&app_handle)?;

    let boss_with_path = bosses
        .iter()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    let roles_option = roles_from_strings(&roles);
    let mut prefs = load_timer_preferences();

    for timer in &boss_with_path.boss.timers {
        let key = boss_timer_key(&boss_with_path.boss.area_name, &boss_with_path.boss.name, &timer.id);
        prefs.update_roles(&key, roles_option.clone());
    }
    save_timer_preferences(&prefs)?;

    // Update live session
    if let Some(session) = service.shared.session.read().await.as_ref() {
        let session = session.read().await;
        if let Some(timer_mgr) = session.timer_manager()
            && let Ok(mut mgr) = timer_mgr.lock()
        {
            mgr.set_preferences(prefs);
        }
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Delete an encounter item.
#[tauri::command]
pub async fn delete_encounter_item(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    item_type: String,
    item_id: String,
    boss_id: String,
    file_path: String,
) -> Result<(), String> {
    let file_path_buf = PathBuf::from(&file_path);
    let legacy = opted_out(&service);

    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        // Bundled file - only delete from custom overlay
        if item_exists_in_custom_by_type(&custom_path, &boss_id, &item_type, &item_id) {
            delete_item_from_custom(&custom_path, &boss_id, &item_type, &item_id)?;
        } else {
            return Err(format!("Cannot delete bundled {}s. Disable them instead.", item_type));
        }
    } else {
        // User file - load just this file, delete, save
        let mut bosses = load_file_with_custom(&file_path_buf, false)?;
        let boss = bosses
            .iter_mut()
            .find(|b| b.boss.id == boss_id)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        let removed = match item_type.as_str() {
            "timer" => {
                let n = boss.boss.timers.len();
                boss.boss.timers.retain(|t| t.id != item_id);
                n != boss.boss.timers.len()
            }
            "phase" => {
                let n = boss.boss.phases.len();
                boss.boss.phases.retain(|p| p.id != item_id);
                n != boss.boss.phases.len()
            }
            "counter" => {
                let n = boss.boss.counters.len();
                boss.boss.counters.retain(|c| c.id != item_id);
                n != boss.boss.counters.len()
            }
            "challenge" => {
                let n = boss.boss.challenges.len();
                boss.boss.challenges.retain(|c| c.id != item_id);
                n != boss.boss.challenges.len()
            }
            "entity" => {
                let n = boss.boss.entities.len();
                boss.boss.entities.retain(|e| e.name != item_id);
                n != boss.boss.entities.len()
            }
            _ => return Err(format!("Unknown item type: {}", item_type)),
        };

        if !removed {
            return Err(format!("{} '{}' not found", item_type, item_id));
        }

        let file_bosses: Vec<_> = bosses.iter().map(|b| b.boss.clone()).collect();
        save_bosses_to_file(&file_bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Duplicate a timer — clones it with a new ID and " (Copy)" suffix, appends it to the boss.
#[tauri::command]
pub async fn duplicate_encounter_timer(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    timer_id: String,
    boss_id: String,
    file_path: String,
) -> Result<BossTimerDefinition, String> {
    let file_path_buf = PathBuf::from(&file_path);
    let mut bosses = load_all_bosses(&app_handle)?;

    let boss_with_path = bosses
        .iter_mut()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    let legacy = opted_out(&service);
    if legacy
        && let Some(shown) = load_file_with_custom(&file_path_buf, true)?
            .into_iter()
            .find(|b| b.boss.id == boss_id)
    {
        boss_with_path.boss = shown.boss;
    }

    let mut new_timer = boss_with_path
        .boss
        .timers
        .iter()
        .find(|t| t.id == timer_id)
        .cloned()
        .ok_or_else(|| format!("Timer '{}' not found", timer_id))?;

    new_timer.name = format!("{} (Copy)", new_timer.name);
    new_timer.id = generate_dsl_id(&boss_id, &new_timer.name);

    // Ensure uniqueness — append counter if needed
    let mut candidate = new_timer.id.clone();
    let mut n = 2u32;
    while boss_with_path.boss.timers.iter().any(|t| t.id == candidate) {
        candidate = format!("{}_{}", new_timer.id, n);
        n += 1;
    }
    new_timer.id = candidate;

    boss_with_path.boss.timers.push(new_timer.clone());

    let item = EncounterItem::Timer(new_timer.clone());
    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        save_item_to_custom_file(&custom_path, &file_path_buf, &boss_id, &item, legacy)?;
    } else {
        let file_bosses: Vec<_> = bosses
            .iter()
            .filter(|b| b.file_path == file_path_buf)
            .map(|b| b.boss.clone())
            .collect();
        save_bosses_to_file(&file_bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(new_timer)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Area Index & Creation Commands
// ═══════════════════════════════════════════════════════════════════════════════

/// Response type for area index entries (matches frontend AreaListItem)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaListItem {
    pub name: String,
    pub area_id: i64,
    pub file_path: String,
    pub category: String,
    pub boss_count: usize,
    pub timer_count: usize,
    /// A user-created area file with no bundled counterpart: it can be deleted
    pub is_user: bool,
}

/// Enabled timers on Timers A and B, with timer preferences applied
#[tauri::command]
pub async fn get_timer_overlay_counts(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
) -> Result<baras_types::TimerOverlayCounts, String> {
    use baras_core::timers::TimerDisplayTarget;
    use baras_types::TimerTargetCount;

    // Through the area index, as the Timers tab loads them: legacy copies only stand in when opted out
    let legacy = opted_out(&service);
    let mut bosses = Vec::new();
    for area in get_area_index(app_handle).await? {
        bosses.extend(load_file_with_custom(Path::new(&area.file_path), legacy).unwrap_or_default());
    }
    let prefs = load_timer_preferences();
    let mut counts = baras_types::TimerOverlayCounts::default();
    for bwp in &mut bosses {
        let (mut on_a, mut on_b) = (false, false);
        for timer in &mut bwp.boss.timers {
            if let Some(p) = prefs.get(&boss_timer_key(&bwp.boss.area_name, &bwp.boss.name, &timer.id)) {
                if let Some(v) = p.enabled {
                    timer.enabled = v;
                }
                p.apply_to(timer);
            }
            if !timer.enabled {
                continue;
            }
            for (target, count, seen) in [
                (TimerDisplayTarget::TimersA, &mut counts.timers_a, &mut on_a),
                (TimerDisplayTarget::TimersB, &mut counts.timers_b, &mut on_b),
            ] {
                if timer.display_targets.contains(&target) {
                    count.timers += 1;
                    *seen = true;
                }
            }
        }
        let add = |c: &mut TimerTargetCount, on: bool| c.bosses += on as usize;
        add(&mut counts.timers_a, on_a);
        add(&mut counts.timers_b, on_b);
    }
    Ok(counts)
}

/// Get area index - list of all encounter areas with boss/timer counts.
#[tauri::command]
pub async fn get_area_index(app_handle: AppHandle) -> Result<Vec<AreaListItem>, String> {
    let bundled_dir = get_bundled_encounters_dir(&app_handle).ok_or("Could not find bundled encounter definitions")?;
    let user_dir = get_user_encounters_dir();

    let mut areas = Vec::new();

    // Scan bundled directory
    scan_areas_recursive(&bundled_dir, user_dir.as_deref(), &mut areas)?;

    // Scan user directory for custom areas (not _custom.toml overlays)
    if let Some(ref user_dir) = user_dir
        && user_dir.exists()
    {
        scan_user_only_areas(user_dir, &bundled_dir, &mut areas)?;
    }

    // Sort by name
    areas.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(areas)
}

fn scan_areas_recursive(dir: &Path, user_dir: Option<&Path>, areas: &mut Vec<AreaListItem>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }

    let entries = std::fs::read_dir(dir).map_err(|e| format!("Failed to read directory: {}", e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            scan_areas_recursive(&path, user_dir, areas)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            // Skip custom overlay files
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            if filename.ends_with("_custom.toml") {
                continue;
            }

            if let Ok(Some(area_config)) = load_area_config(&path) {
                // Load bosses to get counts (with custom overlays merged)
                let bosses = load_bosses_with_custom(&path, user_dir).unwrap_or_default();
                let boss_count = bosses.len();
                let timer_count: usize = bosses.iter().map(|b| b.timers.len()).sum();

                let category = area_config.area_type.to_category().to_string();

                areas.push(AreaListItem {
                    name: area_config.name,
                    area_id: area_config.area_id,
                    file_path: path.to_string_lossy().to_string(),
                    category,
                    boss_count,
                    timer_count,
                    is_user: false,
                });
            }
        }
    }

    Ok(())
}

fn scan_user_only_areas(user_dir: &Path, bundled_dir: &Path, areas: &mut Vec<AreaListItem>) -> Result<(), String> {
    let entries = std::fs::read_dir(user_dir).map_err(|e| format!("Failed to read user directory: {}", e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            // Recurse into subdirectories
            scan_user_only_areas(&path, bundled_dir, areas)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();

            // Skip custom overlay files
            if filename.ends_with("_custom.toml") {
                continue;
            }

            // Check if this has a bundled counterpart
            if let Ok(rel) = path.strip_prefix(user_dir)
                && bundled_dir.join(rel).exists()
            {
                continue; // Already included from bundled scan
            }

            // User-only area file
            if let Ok(Some(area_config)) = load_area_config(&path) {
                let bosses = load_bosses_from_file(&path).unwrap_or_default();
                let boss_count = bosses.len();
                let timer_count: usize = bosses.iter().map(|b| b.timers.len()).sum();
                let category = area_config.area_type.to_category().to_string();

                areas.push(AreaListItem {
                    name: area_config.name,
                    area_id: area_config.area_id,
                    file_path: path.to_string_lossy().to_string(),
                    category,
                    boss_count,
                    timer_count,
                    is_user: true,
                });
            }
        }
    }

    Ok(())
}

/// Request to create a new area file (matches frontend NewAreaRequest)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAreaRequest {
    pub name: String,
    pub area_id: i64,
    #[serde(default = "default_operation")]
    pub area_type: String,
}

fn default_operation() -> String {
    "operation".to_string()
}

/// Create a new area file.
#[tauri::command]
pub async fn create_area(area: NewAreaRequest) -> Result<String, String> {
    let user_dir = ensure_user_dir()?;

    // Generate filename from area name
    let filename: String = area
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");

    let file_path = user_dir.join(format!("{}.toml", filename));

    if file_path.exists() {
        return Err(format!("Area file already exists: {}", file_path.display()));
    }

    // Build TOML content
    let area_type = match area.area_type.as_str() {
        "operation" => AreaType::Operation,
        "flashpoint" => AreaType::Flashpoint,
        "lair_boss" => AreaType::LairBoss,
        "training_dummy" => AreaType::TrainingDummy,
        _ => AreaType::OpenWorld,
    };

    let content = format!(
        r#"[area]
name = "{}"
area_id = {}
area_type = "{}"
"#,
        area.name,
        area.area_id,
        area_type
            .to_category()
            .replace("ies", "y")
            .replace("es", "")
            .replace("s", "")
    );

    baras_core::atomic_write::write_atomic(&file_path, content.as_bytes())
        .map_err(|e| format!("Failed to write area file: {}", e))?;

    Ok(file_path.to_string_lossy().to_string())
}

/// Request to create a new boss (matches frontend BossEditItem)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossEditItem {
    pub id: String,
    pub name: String,
    pub area_name: String,
    pub area_id: i64,
    pub file_path: String,
    #[serde(default)]
    pub difficulties: Vec<String>,
}

/// Create a new boss in an area file.
/// For bundled areas, the new boss is written to the `_custom.toml` overlay
/// so that bundled definitions remain untouched.
#[tauri::command]
pub async fn create_boss(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss: BossEditItem,
) -> Result<BossEditItem, String> {
    let file_path = PathBuf::from(&boss.file_path);

    if !file_path.exists() {
        return Err(format!("Area file not found: {}", boss.file_path));
    }

    // Read [area] header from the source file so the boss inherits correct metadata
    let area_config = load_area_config(&file_path).ok().flatten();
    let area_type = area_config.as_ref().map(|a| a.area_type).unwrap_or_default();

    // Create new boss definition with all boss-level area fields populated
    let new_boss = BossEncounterDefinition {
        id: boss.id.clone(),
        name: boss.name.clone(),
        area_name: boss.area_name.clone(),
        area_id: boss.area_id,
        area_type,
        difficulties: boss.difficulties.clone(),
        ..Default::default()
    };

    if let Some(custom_path) = get_custom_path_if_bundled(&file_path, &app_handle) {
        // Bundled area: check for duplicates against merged view (bundled + custom)
        let user_dir = get_user_encounters_dir();
        let merged = load_bosses_with_custom(&file_path, user_dir.as_deref())?;
        if merged.iter().any(|b| b.id == boss.id) {
            return Err(format!("Boss '{}' already exists", boss.id));
        }

        // Write the new boss to the custom overlay file, including the [area]
        // header from the bundled source so the custom file is self-describing.
        let mut custom_bosses = load_bosses_for_edit(&custom_path)?;
        custom_bosses.push(new_boss);
        if let Some(parent) = custom_path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        save_bosses_to_file_with_area(&custom_bosses, &custom_path, area_config)?;
    } else {
        // User file: load, check duplicate, append, save directly
        let mut bosses = load_bosses_for_edit(&file_path)?;
        if bosses.iter().any(|b| b.id == boss.id) {
            return Err(format!("Boss '{}' already exists", boss.id));
        }
        bosses.push(new_boss);
        save_bosses_to_file(&bosses, &file_path)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(boss)
}

/// Delete a user-created boss with its timers, phases and counters. Built-in
/// bosses can only be disabled.
#[tauri::command]
pub async fn delete_boss(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
) -> Result<(), String> {
    let path = PathBuf::from(&file_path);
    if !path.exists() {
        return Err(format!("Area file not found: {}", file_path));
    }
    let not_found = || format!("Boss '{}' not found", boss_id);

    if let Some(custom_path) = get_custom_path_if_bundled(&path, &app_handle) {
        if load_bosses_from_file(&path)?.iter().any(|b| b.id == boss_id) {
            return Err("Built-in bosses can't be deleted, only disabled".to_string());
        }
        if !custom_path.exists() {
            return Err(not_found());
        }
        let mut custom_bosses = load_bosses_for_edit(&custom_path)?;
        let before = custom_bosses.len();
        custom_bosses.retain(|b| b.id != boss_id);
        if custom_bosses.len() == before {
            return Err(not_found());
        }
        save_bosses_to_file_with_area(&custom_bosses, &custom_path, load_area_config(&path).ok().flatten())?;
    } else {
        let mut bosses = load_bosses_for_edit(&path)?;
        let before = bosses.len();
        bosses.retain(|b| b.id != boss_id);
        if bosses.len() == before {
            return Err(not_found());
        }
        save_bosses_to_file(&bosses, &path)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Delete a user-created area file and every boss in it. Bundled areas and
/// their `_custom.toml` overlays are refused.
#[tauri::command]
pub async fn delete_area(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    file_path: String,
) -> Result<(), String> {
    let path = PathBuf::from(&file_path)
        .canonicalize()
        .map_err(|_| format!("Area file not found: {}", file_path))?;
    let user_dir = ensure_user_dir()?
        .canonicalize()
        .map_err(|e| format!("Failed to resolve user directory: {}", e))?;
    let is_user_area = path.starts_with(&user_dir)
        && path.extension().is_some_and(|ext| ext == "toml")
        && !path.to_string_lossy().ends_with("_custom.toml")
        && get_custom_path_if_bundled(&path, &app_handle).is_none();
    if !is_user_area {
        return Err("Only areas you created can be deleted".to_string());
    }

    std::fs::remove_file(&path).map_err(|e| format!("Failed to delete area file: {}", e))?;
    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Change one field of a boss. A bundled boss gets the change written to its
/// custom overlay file (creating a stub entry there if needed); a user file is
/// edited in place.
async fn patch_boss(
    app_handle: &AppHandle,
    service: &ServiceHandle,
    boss_id: String,
    file_path: String,
    patch: impl Fn(&mut BossEncounterDefinition),
) -> Result<(), String> {
    let file_path_buf = PathBuf::from(&file_path);

    if !file_path_buf.exists() {
        return Err(format!("Area file not found: {}", file_path));
    }

    if let Some(custom_path) = custom_target(&file_path_buf, app_handle, &boss_id, opted_out(service)) {
        let area_config = load_area_config(&file_path_buf).ok().flatten();

        let mut custom_bosses = load_bosses_for_edit(&custom_path)?;

        if let Some(boss) = custom_bosses.iter_mut().find(|b| b.id == boss_id) {
            patch(boss);
        } else {
            let mut stub = BossEncounterDefinition {
                id: boss_id.clone(),
                ..Default::default()
            };
            patch(&mut stub);
            custom_bosses.push(stub);
        }

        if let Some(parent) = custom_path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        save_bosses_to_file_with_area(&custom_bosses, &custom_path, area_config)?;
    } else {
        let mut bosses = load_bosses_for_edit(&file_path_buf)?;
        let boss = bosses
            .iter_mut()
            .find(|b| b.id == boss_id)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;
        patch(boss);
        save_bosses_to_file(&bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Update notes on a boss definition
#[tauri::command]
pub async fn update_boss_notes(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    notes: Option<String>,
) -> Result<(), String> {
    // An absent key in the custom file means "keep the bundled note", so clearing one is stored as ""
    let bundled = get_custom_path_if_bundled(&PathBuf::from(&file_path), &app_handle).is_some();
    let notes = notes.or_else(|| bundled.then(String::new));
    patch_boss(&app_handle, &service, boss_id, file_path, |b| b.notes = notes.clone()).await
}

/// Replace a boss definition's replay maps
#[tauri::command]
pub async fn update_boss_maps(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    maps: Vec<baras_types::MapDefinition>,
) -> Result<(), String> {
    for (i, map) in maps.iter().enumerate() {
        if let Some(problem) = map.problem() {
            return Err(format!("Map {} {problem}", i + 1));
        }
        crate::service::map_store::image_mime(&map.image)?;
    }
    patch_boss(&app_handle, &service, boss_id, file_path, |b| b.maps = maps.clone()).await
}

/// Toggle a boss definition's enabled state
#[tauri::command]
pub async fn update_boss_enabled(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    enabled: bool,
) -> Result<(), String> {
    patch_boss(&app_handle, &service, boss_id, file_path, |b| b.enabled = enabled).await
}

/// Mark whether a boss is the final boss of its area
#[tauri::command]
pub async fn update_boss_is_final_boss(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    is_final_boss: bool,
) -> Result<(), String> {
    patch_boss(&app_handle, &service, boss_id, file_path, |b| {
        b.is_final_boss = is_final_boss
    })
    .await
}

// ═══════════════════════════════════════════════════════════════════════════════
// Boss Notes Selector (for Session tab)
// ═══════════════════════════════════════════════════════════════════════════════

/// A boss with notes info for the selector dropdown
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BossNotesInfo {
    /// Boss definition ID
    pub id: String,
    /// Boss display name
    pub name: String,
    /// Whether this boss has notes
    pub has_notes: bool,
}

/// Get list of bosses with notes status for the current area
/// Returns empty list if no area is loaded
#[tauri::command]
pub async fn get_area_bosses_for_notes(service: State<'_, ServiceHandle>) -> Result<Vec<BossNotesInfo>, String> {
    service.get_area_bosses_for_notes().await
}

/// Send notes for a specific boss to the overlay
#[tauri::command]
pub async fn select_boss_notes(service: State<'_, ServiceHandle>, boss_id: String) -> Result<(), String> {
    service.select_boss_notes(&boss_id).await
}

// ═══════════════════════════════════════════════════════════════════════════════
// Export / Import Commands
// ═══════════════════════════════════════════════════════════════════════════════

use baras_core::boss::BossConfig;

/// Export response with TOML content and whether it came from a bundled area's custom overlay.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub toml: String,
    pub is_bundled: bool,
}

/// Export user-customized encounter definition(s) as a TOML string, with the player's timer
/// preferences folded in. For bundled areas: the `_custom.toml` overlay content plus every bundled
/// timer the player set preferences on. For user areas: the file.
/// Returns Err if there are no user customizations to export.
#[tauri::command]
pub async fn export_encounter_toml(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss_id: Option<String>,
    file_path: String,
) -> Result<ExportResult, String> {
    let path = PathBuf::from(&file_path);
    if !path.exists() {
        return Err(format!("File not found: {}", file_path));
    }

    let is_bundled = get_custom_path_if_bundled(&path, &app_handle).is_some();

    let prefs = load_timer_preferences();
    let mut bosses = if let Some(custom_path) = get_custom_path_if_bundled(&path, &app_handle) {
        // Bundled area — custom overlay content plus the bundled timers carrying preferences
        let mut bosses = match custom_path.exists() {
            true => load_bosses_from_file(&custom_path)?,
            false => Vec::new(),
        };
        let bundled = load_bosses_with_custom_legacy(&path, None, opted_out(&service)).unwrap_or_default();
        super::timer_prefs_edit::fold_prefs_for_export(&mut bosses, &bundled, &prefs, boss_id.as_deref());
        bosses
    } else {
        // User area — export file directly
        let mut bosses = load_bosses_from_file(&path)?;
        let own = bosses.clone();
        super::timer_prefs_edit::fold_prefs_for_export(&mut bosses, &own, &prefs, None);
        bosses
    };

    if let Some(ref id) = boss_id {
        bosses.retain(|b| b.id == *id);
        if bosses.is_empty() {
            return Err("No custom definitions to export for this boss".to_string());
        }
    }

    if bosses.is_empty() {
        return Err("No custom definitions to export".to_string());
    }

    let area = load_area_config(&path).ok().flatten();
    let config = BossConfig { area, bosses };

    let toml = toml::to_string(&config).map_err(|e| format!("Failed to serialize: {}", e))?;
    Ok(ExportResult { toml, is_bundled })
}

/// Read a file's text content (for import flow — frontend needs file content after dialog).
#[tauri::command]
pub async fn read_import_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("Failed to read {}: {}", path, e))
}

/// Write exported TOML content to a file path (chosen by save dialog on frontend).
#[tauri::command]
pub async fn save_export_file(path: String, content: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {}", e))?;
    }
    baras_core::atomic_write::write_atomic(&p, content.as_bytes()).map_err(|e| format!("Failed to write file: {}", e))
}

/// Preview item for import diff
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemDiff {
    pub item_type: String,
    pub name: String,
    pub id: String,
}

/// Per-boss preview for import
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBossPreview {
    pub boss_id: String,
    pub boss_name: String,
    pub is_new_boss: bool,
    pub items_to_replace: Vec<ImportItemDiff>,
    pub items_to_add: Vec<ImportItemDiff>,
    pub items_unchanged: usize,
}

/// Full import preview response
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub source_area_name: Option<String>,
    pub bosses: Vec<ImportBossPreview>,
    pub is_new_area: bool,
    pub errors: Vec<String>,
}

/// Preview an import — parse the TOML and compute diffs against the target area.
#[tauri::command]
pub async fn preview_import_encounter(
    toml_content: String,
    target_file_path: Option<String>,
) -> Result<ImportPreview, String> {
    let config: BossConfig = toml::from_str(&toml_content).map_err(|e| format!("Invalid TOML: {}", e))?;

    let source_area_name = config.area.as_ref().map(|a| a.name.clone());

    // Validate: must contain at least one boss
    let mut errors = Vec::new();
    if config.bosses.is_empty() {
        errors.push("No boss definitions found in file".to_string());
    }
    for boss in &config.bosses {
        if boss.id.is_empty() {
            errors.push(format!("Boss missing ID: '{}'", boss.name));
        }
    }

    // Check area_id mismatch when importing into an existing area
    if let Some(ref tp) = target_file_path {
        let target_path = PathBuf::from(tp);
        if let Some(source_area) = config.area.as_ref()
            && let Ok(Some(target_area)) = load_area_config(&target_path)
            && source_area.area_id != 0
            && target_area.area_id != 0
            && source_area.area_id != target_area.area_id
        {
            errors.push(format!(
                "Area mismatch: source is \"{}\" (ID {}) but target is \"{}\" (ID {})",
                source_area.name, source_area.area_id, target_area.name, target_area.area_id,
            ));
        }
    }

    let is_new_area = target_file_path.is_none();

    // Load existing bosses from target for diff computation
    let existing_bosses: Vec<BossEncounterDefinition> = if let Some(ref tp) = target_file_path {
        let path = PathBuf::from(tp);
        if path.exists() {
            load_file_with_custom(&path, false)?
                .into_iter()
                .map(|b| b.boss)
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let boss_previews: Vec<ImportBossPreview> = config
        .bosses
        .iter()
        .map(|imported| {
            let existing = existing_bosses.iter().find(|b| b.id == imported.id);
            // Resolve display name: imported name → existing name → boss ID
            let display_name = if !imported.name.is_empty() {
                imported.name.clone()
            } else if let Some(e) = existing {
                if !e.name.is_empty() {
                    e.name.clone()
                } else {
                    imported.id.clone()
                }
            } else {
                imported.id.clone()
            };

            if let Some(existing) = existing {
                // Existing boss — compute item-level diffs
                let mut to_replace = Vec::new();
                let mut to_add = Vec::new();
                let mut unchanged = 0usize;

                diff_items(
                    &imported.timers,
                    &existing.timers,
                    |t| &t.id,
                    |t| &t.name,
                    "timer",
                    &mut to_replace,
                    &mut to_add,
                    &mut unchanged,
                );
                diff_items(
                    &imported.phases,
                    &existing.phases,
                    |p| &p.id,
                    |p| &p.name,
                    "phase",
                    &mut to_replace,
                    &mut to_add,
                    &mut unchanged,
                );
                diff_items(
                    &imported.counters,
                    &existing.counters,
                    |c| &c.id,
                    |c| &c.name,
                    "counter",
                    &mut to_replace,
                    &mut to_add,
                    &mut unchanged,
                );
                diff_items(
                    &imported.challenges,
                    &existing.challenges,
                    |c| &c.id,
                    |c| &c.name,
                    "challenge",
                    &mut to_replace,
                    &mut to_add,
                    &mut unchanged,
                );
                diff_items(
                    &imported.entities,
                    &existing.entities,
                    |e| &e.name,
                    |e| &e.name,
                    "entity",
                    &mut to_replace,
                    &mut to_add,
                    &mut unchanged,
                );

                ImportBossPreview {
                    boss_id: imported.id.clone(),
                    boss_name: display_name,
                    is_new_boss: false,
                    items_to_replace: to_replace,
                    items_to_add: to_add,
                    items_unchanged: unchanged,
                }
            } else {
                // New boss — all items are adds
                let mut to_add = Vec::new();
                for t in &imported.timers {
                    to_add.push(ImportItemDiff {
                        item_type: "timer".into(),
                        name: t.name.clone(),
                        id: t.id.clone(),
                    });
                }
                for p in &imported.phases {
                    to_add.push(ImportItemDiff {
                        item_type: "phase".into(),
                        name: p.name.clone(),
                        id: p.id.clone(),
                    });
                }
                for c in &imported.counters {
                    to_add.push(ImportItemDiff {
                        item_type: "counter".into(),
                        name: c.name.clone(),
                        id: c.id.clone(),
                    });
                }
                for c in &imported.challenges {
                    to_add.push(ImportItemDiff {
                        item_type: "challenge".into(),
                        name: c.name.clone(),
                        id: c.id.clone(),
                    });
                }
                for e in &imported.entities {
                    to_add.push(ImportItemDiff {
                        item_type: "entity".into(),
                        name: e.name.clone(),
                        id: e.name.clone(),
                    });
                }

                ImportBossPreview {
                    boss_id: imported.id.clone(),
                    boss_name: display_name,
                    is_new_boss: true,
                    items_to_replace: Vec::new(),
                    items_to_add: to_add,
                    items_unchanged: 0,
                }
            }
        })
        .collect();

    Ok(ImportPreview {
        source_area_name,
        bosses: boss_previews,
        is_new_area,
        errors,
    })
}

/// Diff helper: categorize imported items as replace/add/unchanged vs existing.
fn diff_items<T>(
    imported: &[T],
    existing: &[T],
    get_id: impl Fn(&T) -> &String,
    get_name: impl Fn(&T) -> &String,
    item_type: &str,
    to_replace: &mut Vec<ImportItemDiff>,
    to_add: &mut Vec<ImportItemDiff>,
    unchanged: &mut usize,
) {
    for item in imported {
        let id = get_id(item);
        if existing.iter().any(|e| get_id(e) == id) {
            to_replace.push(ImportItemDiff {
                item_type: item_type.to_string(),
                name: get_name(item).clone(),
                id: id.clone(),
            });
        } else {
            to_add.push(ImportItemDiff {
                item_type: item_type.to_string(),
                name: get_name(item).clone(),
                id: id.clone(),
            });
        }
    }
    // Count existing items NOT in the import
    for item in existing {
        let id = get_id(item);
        if !imported.iter().any(|i| get_id(i) == id) {
            *unchanged += 1;
        }
    }
}

/// Execute an import — merge imported bosses into target area file.
#[tauri::command]
pub async fn import_encounter_toml(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    toml_content: String,
    target_file_path: Option<String>,
) -> Result<(), String> {
    let config: BossConfig = toml::from_str(&toml_content).map_err(|e| format!("Invalid TOML: {}", e))?;

    if config.bosses.is_empty() {
        return Err("No boss definitions found".to_string());
    }

    match target_file_path {
        None => {
            // New area — write a new file in user encounters dir
            let area = config
                .area
                .as_ref()
                .ok_or("Import file has no [area] header, so a new area cannot be created")?;
            let user_dir = ensure_user_dir()?;
            let filename: String = area
                .name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect::<String>()
                .split('_')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("_");
            let file_path = user_dir.join(format!("{}.toml", filename));

            let content = toml::to_string(&config).map_err(|e| format!("Failed to serialize: {}", e))?;
            baras_core::atomic_write::write_atomic(&file_path, content.as_bytes())
                .map_err(|e| format!("Failed to write file: {}", e))?;
        }
        Some(ref tp) => {
            let file_path = PathBuf::from(tp);
            let custom_path = get_custom_path_if_bundled(&file_path, &app_handle);
            let mut imported = config.bosses;
            if custom_path.is_some() {
                // Bundled area: cosmetic values become preferences, structural edits merge below
                let bundled = load_bosses_with_custom_legacy(&file_path, None, opted_out(&service)).unwrap_or_default();
                let history = get_bundled_encounters_dir(&app_handle)
                    .and_then(|d| TimerHistory::load(&d.join(TIMER_HISTORY_FILE)).ok())
                    .unwrap_or_default();
                let mut prefs = load_timer_preferences();
                if super::timer_prefs_edit::split_import(&mut imported, &bundled, &history, &mut prefs) > 0 {
                    if let Some(prefs_path) = timer_preferences_path() {
                        super::timer_prefs_edit::backup_before_import(&prefs_path)?;
                    }
                    save_timer_preferences(&prefs)?;
                    super::timer_prefs_edit::push_to_session(&service, prefs).await;
                }
                imported.retain(|b| !is_bare_boss_entry(b));
            }
            // Bundled area → merge into _custom.toml
            let write_path = custom_path.unwrap_or_else(|| file_path.clone());
            if imported.is_empty() {
                let _ = service.reload_timer_definitions().await;
                return Ok(());
            }
            super::timer_prefs_edit::backup_before_import(&write_path)?;

            // Load existing bosses from write target
            let mut existing_bosses = load_bosses_for_edit(&write_path)?;

            // Merge each imported boss
            for imported_boss in imported {
                if let Some(existing) = existing_bosses.iter_mut().find(|b| b.id == imported_boss.id) {
                    merge_boss_definition(existing, imported_boss);
                } else {
                    existing_bosses.push(imported_boss);
                }
            }

            if let Some(parent) = write_path.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            save_bosses_to_file(&existing_bosses, &write_path)?;
        }
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

#[cfg(test)]
#[path = "encounters_tests.rs"]
mod tests;
