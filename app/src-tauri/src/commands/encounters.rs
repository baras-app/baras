use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

use baras_core::boss::{
    AreaType, BossEncounterDefinition, BossTimerDefinition, BossWithPath, ChallengeDefinition, CounterDefinition,
    EncounterItem, EncounterItemKind, PhaseDefinition, find_custom_file, is_bare_boss_entry, load_area_config,
    load_bosses_for_edit, load_bosses_from_file, load_bosses_with_custom, load_bosses_with_custom_legacy,
    load_bosses_with_paths, merge_boss_definition, opted_out_edit_target, save_bosses_to_file,
    save_bosses_to_file_with_area,
};
use baras_core::timers::history::{TIMER_HISTORY_FILE, TimerHistory};
use baras_core::timers::{TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key};
use baras_types::{
    AreaListItem, BossEditItem, BossWithPathResponse, ExportResult, ImportBossPreview, ImportItemDiff, ImportPreview,
    NewAreaRequest,
};

use crate::paths::bundled_encounters_dir;
use crate::service::ServiceHandle;
use baras_core::paths::{timer_preferences_file, user_encounters_dir};
use tracing::debug;

// ═══════════════════════════════════════════════════════════════════════════════
// Core Types
// ═══════════════════════════════════════════════════════════════════════════════

fn boss_response(bwp: BossWithPath) -> BossWithPathResponse {
    BossWithPathResponse {
        boss: bwp.boss,
        file_path: bwp.file_path.to_string_lossy().to_string(),
        category: bwp.category,
        ..Default::default()
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tauri Path Helpers (only Tauri-specific logic lives here)
// ═══════════════════════════════════════════════════════════════════════════════

pub(crate) fn ensure_user_dir() -> Result<PathBuf, String> {
    let dir = user_encounters_dir().ok_or("Could not determine user config directory")?;
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create dir: {}", e))?;
    }
    Ok(dir)
}

pub(super) fn load_all_bosses(app_handle: &AppHandle) -> Result<Vec<BossWithPath>, String> {
    let bundled_dir = bundled_encounters_dir(app_handle).ok_or("Could not find bundled encounter definitions")?;
    let user_dir = ensure_user_dir()?;

    let mut results = load_bosses_with_paths(&bundled_dir)?;

    // Pass 1: merge custom overlays into bundled bosses, remembering each overlay's bundled path + category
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

    // Pass 2: custom-only bosses keep the bundled file_path so saves route back to _custom.toml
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

    if user_dir.exists() {
        for bwp in load_bosses_with_paths(&user_dir)? {
            let filename = bwp.file_path.file_name().unwrap_or_default().to_string_lossy();
            if filename.ends_with("_custom.toml") {
                continue;
            }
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
    let bundled_dir = bundled_encounters_dir(app_handle)?;
    let user_dir = user_encounters_dir()?;

    let canonical_file = file_path.canonicalize().unwrap_or_else(|_| file_path.to_path_buf());
    let canonical_bundled = bundled_dir.canonicalize().unwrap_or_else(|_| bundled_dir.clone());

    if canonical_file.starts_with(&canonical_bundled) {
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

/// All 3 roles → None (no preference override)
fn roles_from_strings(roles: &[String]) -> Option<Vec<baras_core::game_data::Role>> {
    let parsed: Vec<_> = roles.iter().filter_map(|s| s.parse().ok()).collect();
    (parsed.len() < 3).then_some(parsed)
}

fn generate_dsl_id(boss_id: &str, name: &str) -> String {
    format!("{}_{}", boss_id, baras_core::dsl::slugify(name))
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
    let user_dir = user_encounters_dir();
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

/// `legacy`: show the bosses as before dynamic boss timers (user opted out)
fn load_file_with_custom(file_path: &Path, legacy: bool) -> Result<Vec<BossWithPath>, String> {
    let user_dir = user_encounters_dir();
    debug!(file_path = ?file_path, user_dir = ?user_dir, "load_file_with_custom");

    let bosses = load_bosses_with_custom_legacy(file_path, user_dir.as_deref(), legacy)?;
    debug!(count = bosses.len(), "Loaded boss definitions");
    for boss in &bosses {
        debug!(
            name = %boss.name,
            id = %boss.id,
            timer_count = boss.timers.len(),
            "Boss loaded"
        );
    }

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

fn item_exists_in_custom(custom_path: &Path, boss_id: &str, kind: EncounterItemKind, item_id: &str) -> bool {
    if !custom_path.exists() {
        return false;
    }

    load_bosses_from_file(custom_path)
        .ok()
        .map(|bosses| bosses.iter().any(|b| b.id == boss_id && b.has_item(kind, item_id)))
        .unwrap_or(false)
}

fn delete_item_from_custom(
    custom_path: &Path,
    boss_id: &str,
    kind: EncounterItemKind,
    item_id: &str,
) -> Result<(), String> {
    let mut bosses = load_bosses_for_edit(custom_path)?;

    for boss in bosses.iter_mut().filter(|b| b.id == boss_id) {
        boss.remove_item(kind, item_id);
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

/// Pref fields are reset to bundled values first so `_custom.toml` only stores real definition
/// changes; an item byte-equal to bundled is removed instead.
fn save_item_to_custom_file(
    custom_path: &Path,
    bundled_path: &Path,
    boss_id: &str,
    item: &EncounterItem,
    legacy: bool,
) -> Result<(), String> {
    let bundled_boss = load_bosses_with_custom_legacy(bundled_path, None, legacy)
        .ok()
        .and_then(|bs| bs.into_iter().find(|b| b.id == boss_id));

    let mut item_for_save = item.clone();
    match &mut item_for_save {
        EncounterItem::Timer(t) => match bundled_boss
            .as_ref()
            .and_then(|b| b.timers.iter().find(|x| x.id == t.id))
        {
            // cosmetic fields, enabled, audio on/off and roles are preferences
            Some(b) => baras_core::timers::reset_cosmetic(t, b),
            // Custom-only timer — roles still belong in prefs.
            None => t.roles = vec![],
        },
        EncounterItem::Phase(p) => {
            if let Some(b) = bundled_boss
                .as_ref()
                .and_then(|b| b.phases.iter().find(|x| x.id == p.id))
            {
                p.enabled = b.enabled;
            }
        }
        EncounterItem::Counter(c) => {
            if let Some(b) = bundled_boss
                .as_ref()
                .and_then(|b| b.counters.iter().find(|x| x.id == c.id))
            {
                c.enabled = b.enabled;
            }
        }
        EncounterItem::Challenge(_) | EncounterItem::Entity(_) => {}
    }

    let matches_bundled = !matches!(item_for_save, EncounterItem::Entity(_))
        && bundled_boss.as_ref().is_some_and(|b| b.contains_item(&item_for_save));
    if matches_bundled {
        let kind = item_for_save.kind();
        if item_exists_in_custom(custom_path, boss_id, kind, item.id()) {
            return delete_item_from_custom(custom_path, boss_id, kind, item.id());
        }
        return Ok(());
    }

    let mut bosses = load_bosses_for_edit(custom_path)?;

    let mut temp = BossEncounterDefinition {
        id: boss_id.to_string(),
        ..Default::default()
    };
    temp.upsert_item(item_for_save);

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

pub(super) fn load_timer_preferences() -> TimerPreferences {
    timer_preferences_file()
        .and_then(|p| TimerPreferences::load(&p).ok())
        .unwrap_or_default()
}

pub(super) fn save_timer_preferences(prefs: &TimerPreferences) -> Result<(), String> {
    let path = timer_preferences_file().ok_or("Could not determine preferences path")?;
    prefs.save(&path).map_err(|e| e.to_string())
}

/// Prefs live in `timer_preferences.toml`, so they don't mark a timer modified
fn timer_eq_ignoring_prefs(a: &BossTimerDefinition, b: &BossTimerDefinition) -> bool {
    let mut a_norm = a.clone();
    baras_core::timers::reset_cosmetic(&mut a_norm, b);
    a_norm == *b
}

/// The legacy version when opted out; none for the player's own files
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

fn phase_eq_ignoring_prefs(a: &PhaseDefinition, b: &PhaseDefinition) -> bool {
    let mut a_norm = a.clone();
    a_norm.enabled = b.enabled;
    a_norm == *b
}

fn counter_eq_ignoring_prefs(a: &CounterDefinition, b: &CounterDefinition) -> bool {
    let mut a_norm = a.clone();
    a_norm.enabled = b.enabled;
    a_norm == *b
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tauri Commands
// ═══════════════════════════════════════════════════════════════════════════════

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

    // Explicit roles prefs are tracked so an intentional empty vec (hidden for all roles) isn't normalized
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

            // After comparison so it doesn't affect modified detection; an explicit empty roles pref means hidden
            for timer in &mut bwp.boss.timers {
                if timer.roles.is_empty() && !has_roles_pref.contains(&timer.id) {
                    timer.roles = vec!["Tank".into(), "Healer".into(), "Dps".into()];
                }
            }

            let is_builtin = bundled_timers.contains_key(&bwp.boss.id);
            let timer_pref_fields = pref_fields.remove(&bwp.boss.id).unwrap_or_default();
            let mut resp = boss_response(bwp);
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

    let boss_with_path = bosses
        .iter_mut()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    let generated_id = match &mut item {
        EncounterItem::Timer(t) => Some((&mut t.id, &t.name)),
        EncounterItem::Phase(p) => Some((&mut p.id, &p.name)),
        EncounterItem::Counter(c) => Some((&mut c.id, &c.name)),
        EncounterItem::Challenge(c) => Some((&mut c.id, &c.name)),
        EncounterItem::Entity(_) => None,
    };
    if let Some((id, name)) = generated_id
        && id.is_empty()
    {
        *id = generate_dsl_id(&boss_id, name);
    }
    if boss_with_path.boss.has_item(item.kind(), item.id()) {
        return Err(format!("{} '{}' already exists", item.kind().label(), item.id()));
    }
    boss_with_path.boss.upsert_item(item.clone());

    let legacy = opted_out(&service);
    ensure_dynamic_timers_valid(&file_path_buf, &boss_id, &item, legacy)?;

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

    let boss_with_path = bosses
        .iter()
        .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
        .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

    let item_id = original_id.as_deref().unwrap_or_else(|| item.id());

    match &item {
        EncounterItem::Timer(t) => {
            let mut prefs = load_timer_preferences();
            let key = boss_timer_key(&boss_with_path.boss.area_name, &boss_with_path.boss.name, &t.id);
            prefs.update_enabled(&key, t.enabled);
            prefs.update_audio_enabled(&key, t.audio.enabled);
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

    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        save_item_to_custom_file(&custom_path, &file_path_buf, &boss_id, &item, legacy)?;
    } else {
        let mut bosses = load_all_bosses(&app_handle)?;
        let boss = bosses
            .iter_mut()
            .find(|b| b.boss.id == boss_id && b.file_path == file_path_buf)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        let mut item_for_save = item.clone();
        if let EncounterItem::Timer(t) = &mut item_for_save {
            t.roles = vec![]; // roles are stored in preferences, not definitions
        }
        boss.boss.replace_item(item_id, item_for_save);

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

#[tauri::command]
pub async fn delete_encounter_item(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    item_type: String,
    item_id: String,
    boss_id: String,
    file_path: String,
) -> Result<(), String> {
    let kind: EncounterItemKind = item_type.parse()?;
    let file_path_buf = PathBuf::from(&file_path);
    let legacy = opted_out(&service);

    if let Some(custom_path) = custom_target(&file_path_buf, &app_handle, &boss_id, legacy) {
        if item_exists_in_custom(&custom_path, &boss_id, kind, &item_id) {
            delete_item_from_custom(&custom_path, &boss_id, kind, &item_id)?;
        } else {
            return Err(format!("Cannot delete bundled {kind}s. Disable them instead."));
        }
    } else {
        let mut bosses = load_file_with_custom(&file_path_buf, false)?;
        let boss = bosses
            .iter_mut()
            .find(|b| b.boss.id == boss_id)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        let removed = boss.boss.remove_item(kind, &item_id);

        if !removed {
            return Err(format!("{kind} '{item_id}' not found"));
        }

        let file_bosses: Vec<_> = bosses.iter().map(|b| b.boss.clone()).collect();
        save_bosses_to_file(&file_bosses, &file_path_buf)?;
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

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

#[tauri::command]
pub async fn get_timer_overlay_counts(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
) -> Result<baras_types::TimerOverlayCounts, String> {
    use baras_core::timers::TimerDisplayTarget;
    use baras_types::TimerTargetCount;

    if let Some(counts) = service
        .shared
        .timer_overlay_counts
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
    {
        return Ok(counts);
    }
    // Through the area index, as the Timers tab loads them: legacy copies only stand in when opted out
    let legacy = opted_out(&service);
    let mut bosses = Vec::new();
    for area in get_area_index(app_handle, service.clone()).await? {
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
    *service
        .shared
        .timer_overlay_counts
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(counts.clone());
    Ok(counts)
}

#[tauri::command]
pub async fn get_area_index(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
) -> Result<Vec<AreaListItem>, String> {
    if let Some(areas) = service
        .shared
        .area_list
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
    {
        return Ok(areas);
    }
    let areas = scan_area_list(&app_handle)?;
    *service.shared.area_list.lock().unwrap_or_else(|p| p.into_inner()) = Some(areas.clone());
    Ok(areas)
}

fn scan_area_list(app_handle: &AppHandle) -> Result<Vec<AreaListItem>, String> {
    let bundled_dir = bundled_encounters_dir(app_handle).ok_or("Could not find bundled encounter definitions")?;
    let user_dir = user_encounters_dir();

    let mut areas = Vec::new();

    scan_areas_recursive(&bundled_dir, user_dir.as_deref(), &mut areas)?;

    if let Some(ref user_dir) = user_dir
        && user_dir.exists()
    {
        scan_user_only_areas(user_dir, &bundled_dir, &mut areas)?;
    }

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
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            if filename.ends_with("_custom.toml") {
                continue;
            }

            if let Ok(Some(area_config)) = load_area_config(&path) {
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
            scan_user_only_areas(&path, bundled_dir, areas)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();

            if filename.ends_with("_custom.toml") {
                continue;
            }

            if let Ok(rel) = path.strip_prefix(user_dir)
                && bundled_dir.join(rel).exists()
            {
                continue;
            }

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

#[tauri::command]
pub async fn create_area(service: State<'_, ServiceHandle>, area: NewAreaRequest) -> Result<String, String> {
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

    if file_path.exists() {
        return Err(format!("Area file already exists: {}", file_path.display()));
    }

    let area_type = match area.area_type.as_str() {
        "operation" => AreaType::Operation,
        "flashpoint" => AreaType::Flashpoint,
        "uprising" => AreaType::Uprising,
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

    let _ = service.reload_timer_definitions().await;
    Ok(file_path.to_string_lossy().to_string())
}

/// Bundled areas get the new boss in the `_custom.toml` overlay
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

    let area_config = load_area_config(&file_path).ok().flatten();
    let area_type = area_config.as_ref().map(|a| a.area_type).unwrap_or_default();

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
        let user_dir = user_encounters_dir();
        let merged = load_bosses_with_custom(&file_path, user_dir.as_deref())?;
        if merged.iter().any(|b| b.id == boss.id) {
            return Err(format!("Boss '{}' already exists", boss.id));
        }

        let mut custom_bosses = load_bosses_for_edit(&custom_path)?;
        custom_bosses.push(new_boss);
        if let Some(parent) = custom_path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        save_bosses_to_file_with_area(&custom_bosses, &custom_path, area_config)?;
    } else {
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

/// Built-in bosses can only be disabled.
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

/// Bundled areas and their `_custom.toml` overlays are refused.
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

/// Bundled bosses get the change in their custom overlay (stub entry if needed).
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BossNotesInfo {
    pub id: String,
    pub name: String,
    pub has_notes: bool,
}

#[tauri::command]
pub async fn get_area_bosses_for_notes(service: State<'_, ServiceHandle>) -> Result<Vec<BossNotesInfo>, String> {
    service.get_area_bosses_for_notes().await
}

#[tauri::command]
pub async fn select_boss_notes(service: State<'_, ServiceHandle>, boss_id: String) -> Result<(), String> {
    service.select_boss_notes(&boss_id).await
}

// ═══════════════════════════════════════════════════════════════════════════════
// Export / Import Commands
// ═══════════════════════════════════════════════════════════════════════════════

use baras_core::boss::BossConfig;

/// Timer preferences are folded in. Bundled areas: `_custom.toml` plus bundled timers with prefs;
/// user areas: the file.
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
        let mut bosses = match custom_path.exists() {
            true => load_bosses_from_file(&custom_path)?,
            false => Vec::new(),
        };
        let bundled = load_bosses_with_custom_legacy(&path, None, opted_out(&service)).unwrap_or_default();
        super::timer_prefs_edit::fold_prefs_for_export(&mut bosses, &bundled, &prefs, boss_id.as_deref());
        bosses
    } else {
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

fn toml_dialog(app: &AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog().file().add_filter("TOML files", &["toml"])
}

/// None when cancelled. The dialog runs here so the webview never names a path to read.
#[tauri::command]
pub async fn read_import_file(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = toml_dialog(&app).blocking_pick_file() else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        std::fs::read_to_string(&path)
            .map(Some)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// False when cancelled. The dialog runs here so the webview never names a path to write.
#[tauri::command]
pub async fn save_export_file(app: AppHandle, default_name: String, content: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = toml_dialog(&app).set_file_name(default_name).blocking_save_file() else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        baras_core::atomic_write::write_atomic(&path, content.as_bytes())
            .map(|()| true)
            .map_err(|e| format!("Failed to write file: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_import_encounter(
    toml_content: String,
    target_file_path: Option<String>,
) -> Result<ImportPreview, String> {
    let config: BossConfig = toml::from_str(&toml_content).map_err(|e| format!("Invalid TOML: {}", e))?;

    let source_area_name = config.area.as_ref().map(|a| a.name.clone());

    let mut errors = Vec::new();
    if config.bosses.is_empty() {
        errors.push("No boss definitions found in file".to_string());
    }
    for boss in &config.bosses {
        if boss.id.is_empty() {
            errors.push(format!("Boss missing ID: '{}'", boss.name));
        }
    }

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
    for item in existing {
        let id = get_id(item);
        if !imported.iter().any(|i| get_id(i) == id) {
            *unchanged += 1;
        }
    }
}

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
                let history = bundled_encounters_dir(&app_handle)
                    .and_then(|d| TimerHistory::load(&d.join(TIMER_HISTORY_FILE)).ok())
                    .unwrap_or_default();
                let mut prefs = load_timer_preferences();
                if super::timer_prefs_edit::split_import(&mut imported, &bundled, &history, &mut prefs) > 0 {
                    if let Some(prefs_path) = timer_preferences_file() {
                        super::timer_prefs_edit::backup_before_import(&prefs_path)?;
                    }
                    save_timer_preferences(&prefs)?;
                    super::timer_prefs_edit::push_to_session(&service, prefs).await;
                }
                imported.retain(|b| !is_bare_boss_entry(b));
            }
            let write_path = custom_path.unwrap_or_else(|| file_path.clone());
            if imported.is_empty() {
                let _ = service.reload_timer_definitions().await;
                return Ok(());
            }
            super::timer_prefs_edit::backup_before_import(&write_path)?;

            let mut existing_bosses = load_bosses_for_edit(&write_path)?;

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
