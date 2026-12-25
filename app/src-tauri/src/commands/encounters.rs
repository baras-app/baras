use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

use baras_engine::dsl::{
    AreaConfig, AreaEditor, AreaIndex, AreaIndexEntry, BossConfig, EditError, Layers, build_area_index, slugify,
};
use baras_engine::timers::history::{TIMER_HISTORY_FILE, TimerHistory};
use baras_engine::timers::{TimerPreferences, boss_counter_key, boss_phase_key, boss_timer_key};
use baras_types::{
    AreaListItem, AreaType, BossEditItem, BossEncounterDefinition, BossTimerDefinition, BossWithPathResponse,
    CounterDefinition, EncounterItem, EncounterItemKind, ExportResult, ImportBossPreview, ImportItemDiff,
    ImportPreview, NewAreaRequest, PhaseDefinition,
};

use crate::paths::bundled_encounters_dir;
use crate::service::ServiceHandle;
use baras_core::paths::{timer_preferences_file, user_encounters_dir};
use tracing::debug;

// ═══════════════════════════════════════════════════════════════════════════════
// Core Types
// ═══════════════════════════════════════════════════════════════════════════════

/// An area with everything in it, ours and the player's
pub(super) struct LoadedArea {
    entry: AreaIndexEntry,
    own_dir: PathBuf,
    pub(super) bosses: Vec<BossEncounterDefinition>,
    category: String,
}

impl LoadedArea {
    pub(super) fn boss(&self, boss_id: &str) -> Result<&BossEncounterDefinition, String> {
        let boss = self.bosses.iter().find(|b| b.id == boss_id);
        boss.ok_or_else(|| format!("Boss '{boss_id}' not found"))
    }

    pub(super) fn bundled(&self) -> Vec<BossEncounterDefinition> {
        Layers::read(&self.entry.files).bosses
    }

    fn is_bundled(&self) -> bool {
        !self.entry.files.is_empty()
    }

    /// What the player saves, into their own files
    fn edit<T>(&self, change: impl FnOnce(AreaEditor) -> Result<T, EditError>) -> Result<T, String> {
        change(AreaEditor::new(&self.entry, &self.own_dir)).map_err(|e| {
            let text = e.to_string();
            let mut letters = text.chars();
            letters
                .next()
                .map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
        })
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

fn area_index(app_handle: &AppHandle) -> Result<AreaIndex, String> {
    let bundled_dir = bundled_encounters_dir(app_handle).ok_or("Could not find bundled encounter definitions")?;
    build_area_index(&bundled_dir, Some(&ensure_user_dir()?))
        .map_err(|e| format!("Failed to read the definitions: {e}"))
}

fn load_area(entry: AreaIndexEntry) -> Result<LoadedArea, String> {
    let layers = Layers::read(entry.all_files());
    let area_type = layers.area.map(|a| a.area_type).unwrap_or(AreaType::OpenWorld);
    Ok(LoadedArea {
        entry,
        own_dir: ensure_user_dir()?,
        bosses: layers.bosses,
        category: area_type.to_category().to_string(),
    })
}

/// `file_path` is the area's as in the area list
pub(super) fn area_at(app_handle: &AppHandle, file_path: &str) -> Result<LoadedArea, String> {
    let entry = area_index(app_handle)?
        .into_values()
        .find(|area| area.path() == Path::new(file_path))
        .ok_or_else(|| format!("Area file not found: {file_path}"))?;
    load_area(entry)
}

/// All 3 roles → None (no preference override)
fn roles_from_strings(roles: &[String]) -> Option<Vec<baras_types::Role>> {
    let parsed: Vec<_> = roles.iter().filter_map(|s| s.parse().ok()).collect();
    (parsed.len() < 3).then_some(parsed)
}

fn generate_dsl_id(boss_id: &str, name: &str) -> String {
    format!("{}_{}", boss_id, slugify(name))
}

/// Refuse a timer edit that would let a dynamic timer (one with a Follow ability) feed other timers:
/// the timer manager would make it a fixed one
fn ensure_dynamic_timers_valid(boss: &BossEncounterDefinition, item: &EncounterItem) -> Result<(), String> {
    let EncounterItem::Timer(timer) = item else {
        return Ok(());
    };
    let mut boss = boss.clone();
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

// ═══════════════════════════════════════════════════════════════════════════════
// Timer Preferences
// ═══════════════════════════════════════════════════════════════════════════════

/// For edits: a file with a mistake refuses them instead of being replaced
pub(super) fn load_timer_preferences() -> Result<TimerPreferences, String> {
    let path = timer_preferences_file().ok_or("Could not determine preferences path")?;
    TimerPreferences::load(&path).map_err(|e| {
        let reason = std::error::Error::source(&e).map_or_else(|| e.to_string(), |source| source.to_string());
        format!(
            "{} could not be read, so BARAS leaves it as it is. Fix it, or delete it to start over. {}",
            path.display(),
            super::file_problems::without_quote(&reason)
        )
    })
}

/// To show timers: one mistake in the preferences must not hide them
fn shown_timer_preferences() -> TimerPreferences {
    load_timer_preferences().unwrap_or_else(|e| {
        tracing::warn!("{e}");
        TimerPreferences::default()
    })
}

pub(super) fn save_timer_preferences(prefs: &TimerPreferences) -> Result<(), String> {
    let path = timer_preferences_file().ok_or("Could not determine preferences path")?;
    prefs.save(&path).map_err(|e| e.to_string())
}

/// Prefs live in `timer_preferences.toml`, so they don't mark a timer modified
fn timer_eq_ignoring_prefs(a: &BossTimerDefinition, b: &BossTimerDefinition) -> bool {
    let mut a_norm = a.clone();
    baras_engine::timers::reset_cosmetic(&mut a_norm, b);
    a_norm == *b
}

/// The preferences with this edit in them. None for items that have none
fn preferences_after_edit(
    boss: &BossEncounterDefinition,
    bundled: Option<&BossEncounterDefinition>,
    item_id: &str,
    item: &EncounterItem,
) -> Result<Option<TimerPreferences>, String> {
    use super::timer_prefs_edit::{apply_timer_edit_prefs, switch};

    if matches!(item, EncounterItem::Entity(_) | EncounterItem::Challenge(_)) {
        return Ok(None);
    }
    let mut prefs = load_timer_preferences()?;
    match item {
        EncounterItem::Timer(t) => {
            let key = boss_timer_key(&boss.area_name, &boss.name, &t.id);
            // A definition with default roles needs an explicit "all roles" pref to widen it.
            let has_default_roles = boss.timers.iter().any(|x| x.id == item_id && !x.roles.is_empty());
            let roles_option = roles_from_strings(&t.roles).or_else(|| {
                use baras_types::Role;
                has_default_roles.then(|| vec![Role::Tank, Role::Healer, Role::Dps])
            });
            prefs.update_roles(&key, roles_option);
            let base = bundled.and_then(|b| b.timers.iter().find(|x| x.id == t.id));
            apply_timer_edit_prefs(&mut prefs, &key, base, t);
        }
        EncounterItem::Phase(p) => {
            let key = boss_phase_key(&boss.area_name, &boss.name, &p.id);
            let base = bundled.and_then(|b| b.phases.iter().find(|x| x.id == p.id));
            match switch(p.enabled, base.map(|b| b.enabled)) {
                Some(enabled) => prefs.update_phase_enabled(&key, enabled),
                None => _ = prefs.phases.remove(&key),
            }
        }
        EncounterItem::Counter(c) => {
            let key = boss_counter_key(&boss.area_name, &boss.name, &c.id);
            let base = bundled.and_then(|b| b.counters.iter().find(|x| x.id == c.id));
            match switch(c.enabled, base.map(|b| b.enabled)) {
                Some(enabled) => prefs.update_counter_enabled(&key, enabled),
                None => _ = prefs.counters.remove(&key),
            }
        }
        EncounterItem::Entity(_) | EncounterItem::Challenge(_) => {}
    }
    Ok(Some(prefs))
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
pub async fn fetch_area_bosses(app_handle: AppHandle, file_path: String) -> Result<Vec<BossWithPathResponse>, String> {
    let area = area_at(&app_handle, &file_path)?;
    debug!(count = area.bosses.len(), %file_path, "Loaded bosses for area");
    let originals = area.bundled();
    let category = area.category;
    let mut bosses = area.bosses;

    let prefs = shown_timer_preferences();

    // Explicit roles prefs are tracked so an intentional empty vec (hidden for all roles) isn't normalized
    let mut has_roles_pref: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pref_fields: std::collections::HashMap<String, std::collections::HashMap<String, Vec<&'static str>>> =
        std::collections::HashMap::new();
    for boss in &mut bosses {
        for timer in &mut boss.timers {
            let key = boss_timer_key(&boss.area_name, &boss.name, &timer.id);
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
                        .entry(boss.id.clone())
                        .or_default()
                        .insert(timer.id.clone(), fields);
                }
            }
        }
        for phase in &mut boss.phases {
            let key = boss_phase_key(&boss.area_name, &boss.name, &phase.id);
            if let Some(p) = prefs.get_phase(&key)
                && let Some(v) = p.enabled
            {
                phase.enabled = v;
            }
        }
        for counter in &mut boss.counters {
            let key = boss_counter_key(&boss.area_name, &boss.name, &counter.id);
            if let Some(p) = prefs.get_counter(&key)
                && let Some(v) = p.enabled
            {
                counter.enabled = v;
            }
        }
    }

    Ok(bosses
        .into_iter()
        .map(|mut boss| {
            let original = originals.iter().find(|b| b.id == boss.id);
            let mut builtin_timer_ids = Vec::new();
            let mut modified_timer_ids = Vec::new();
            let mut builtin_phase_ids = Vec::new();
            let mut modified_phase_ids = Vec::new();
            let mut builtin_counter_ids = Vec::new();
            let mut modified_counter_ids = Vec::new();
            let mut builtin_challenge_ids: Vec<String> = Vec::new();
            let mut modified_challenge_ids: Vec<String> = Vec::new();

            if let Some(original_timers) = original.map(|b| &b.timers) {
                for timer in &boss.timers {
                    if let Some(original) = original_timers.iter().find(|t| t.id == timer.id) {
                        if timer_eq_ignoring_prefs(original, timer) {
                            builtin_timer_ids.push(timer.id.clone());
                        } else {
                            modified_timer_ids.push(timer.id.clone());
                        }
                    }
                }
            }

            if let Some(original_phases) = original.map(|b| &b.phases) {
                for phase in &boss.phases {
                    if let Some(original) = original_phases.iter().find(|p| p.id == phase.id) {
                        if phase_eq_ignoring_prefs(original, phase) {
                            builtin_phase_ids.push(phase.id.clone());
                        } else {
                            modified_phase_ids.push(phase.id.clone());
                        }
                    }
                }
            }

            if let Some(original_counters) = original.map(|b| &b.counters) {
                for counter in &boss.counters {
                    if let Some(original) = original_counters.iter().find(|c| c.id == counter.id) {
                        if counter_eq_ignoring_prefs(original, counter) {
                            builtin_counter_ids.push(counter.id.clone());
                        } else {
                            modified_counter_ids.push(counter.id.clone());
                        }
                    }
                }
            }

            if let Some(original_challenges) = original.map(|b| &b.challenges) {
                for challenge in &boss.challenges {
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
            for timer in &mut boss.timers {
                if timer.roles.is_empty() && !has_roles_pref.contains(&timer.id) {
                    timer.roles = vec!["Tank".into(), "Healer".into(), "Dps".into()];
                }
            }

            let is_builtin = original.is_some();
            let timer_pref_fields = pref_fields.remove(&boss.id).unwrap_or_default();
            let mut resp = BossWithPathResponse {
                boss,
                file_path: file_path.clone(),
                category: category.clone(),
                ..Default::default()
            };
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
    let area = area_at(&app_handle, &file_path)?;
    let boss = area.boss(&boss_id)?;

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
    if boss.has_item(item.kind(), item.id()) {
        return Err(format!("{} '{}' already exists", item.kind().label(), item.id()));
    }
    ensure_dynamic_timers_valid(boss, &item)?;
    area.edit(|area| area.set_item(&boss_id, &item, None))?;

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
    let area = area_at(&app_handle, &file_path)?;
    let boss = area.boss(&boss_id)?;
    let item_id = original_id.as_deref().unwrap_or_else(|| item.id());

    ensure_dynamic_timers_valid(boss, &item)?;
    let bundled = area.bundled().into_iter().find(|b| b.id == boss_id);
    let prefs = preferences_after_edit(boss, bundled.as_ref(), item_id, &item)?;
    area.edit(|area| area.set_item(&boss_id, &item, Some(item_id)))?;

    if let Some(prefs) = prefs {
        save_timer_preferences(&prefs)?;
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
    let area = area_at(&app_handle, &file_path)?;
    let boss = area.boss(&boss_id)?;

    let roles_option = roles_from_strings(&roles);
    let mut prefs = load_timer_preferences()?;

    for timer in &boss.timers {
        let key = boss_timer_key(&boss.area_name, &boss.name, &timer.id);
        prefs.update_roles(&key, roles_option.clone());
    }
    save_timer_preferences(&prefs)?;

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
    let area = area_at(&app_handle, &file_path)?;
    if !area.edit(|area| area.remove_item(&boss_id, kind, &item_id))? {
        return Err(match area.boss(&boss_id)?.has_item(kind, &item_id) {
            true => format!("Cannot delete bundled {kind}s. Disable them instead."),
            false => format!("{kind} '{item_id}' not found"),
        });
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Area Index & Creation Commands
// ═══════════════════════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn get_timer_overlay_counts(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
) -> Result<baras_types::TimerOverlayCounts, String> {
    use baras_types::{TimerDisplayTarget, TimerTargetCount};

    if let Some(counts) = service
        .shared
        .timer_overlay_counts
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
    {
        return Ok(counts);
    }
    let index = area_index(&app_handle)?;
    let mut bosses: Vec<BossEncounterDefinition> = index
        .values()
        .flat_map(|area| Layers::read(area.all_files()).bosses)
        .collect();
    let prefs = shown_timer_preferences();
    let mut counts = baras_types::TimerOverlayCounts::default();
    for boss in &mut bosses {
        let (mut on_a, mut on_b) = (false, false);
        for timer in &mut boss.timers {
            if let Some(p) = prefs.get(&boss_timer_key(&boss.area_name, &boss.name, &timer.id)) {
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
    let mut areas = Vec::new();
    for entry in area_index(app_handle)?.into_values() {
        let area = load_area(entry)?;
        areas.push(AreaListItem {
            boss_count: area.bosses.len(),
            timer_count: area.bosses.iter().map(|b| b.timers.len()).sum(),
            is_user: !area.is_bundled(),
            file_path: area.entry.path().to_string_lossy().to_string(),
            category: area.category,
            name: area.entry.name,
            area_id: area.entry.area_id,
        });
    }
    areas.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(areas)
}

fn area_file_name(area_name: &str) -> Result<String, String> {
    let mut slug = slugify(area_name);
    if slug.is_empty() {
        return Err("The area name needs a letter or a digit".to_string());
    }
    if slug.ends_with("_custom") {
        slug.push_str("_area");
    }
    Ok(format!("{slug}.toml"))
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| baras_engine::atomic_write::write_atomic(path, text.as_bytes()))
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

fn write_new_area(user_dir: &Path, area: NewAreaRequest) -> Result<PathBuf, String> {
    let file_path = user_dir.join(area_file_name(&area.name)?);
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
    let header = AreaConfig {
        name: area.name,
        area_id: area.area_id,
        area_type,
        ..Default::default()
    };
    let config = BossConfig {
        area: Some(header),
        ..Default::default()
    };
    let text = toml::to_string(&config).map_err(|e| format!("Failed to serialize: {e}"))?;
    write_file(&file_path, &text)?;
    Ok(file_path)
}

#[tauri::command]
pub async fn create_area(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    area: NewAreaRequest,
) -> Result<String, String> {
    if let Some(existing) = area_index(&app_handle)?.get(&area.area_id) {
        return Err(format!("There already is an area with this ID: {}", existing.name));
    }
    let file_path = write_new_area(&ensure_user_dir()?, area)?;
    let _ = service.reload_timer_definitions().await;
    Ok(file_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn create_boss(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    boss: BossEditItem,
) -> Result<BossEditItem, String> {
    let area = area_at(&app_handle, &boss.file_path)?;
    let new_boss = BossEncounterDefinition {
        id: boss.id.clone(),
        name: boss.name.clone(),
        difficulties: boss.difficulties.clone(),
        ..Default::default()
    };

    area.edit(|area| area.add_boss(&new_boss))?;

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
    area_at(&app_handle, &file_path)?.edit(|area| area.remove_boss(&boss_id))?;

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Bundled areas are refused.
#[tauri::command]
pub async fn delete_area(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    file_path: String,
) -> Result<(), String> {
    let area = area_at(&app_handle, &file_path)?;
    if area.is_bundled() {
        return Err("Only areas you created can be deleted".to_string());
    }
    std::fs::remove_file(area.entry.path()).map_err(|e| format!("Failed to delete area file: {}", e))?;
    let _ = service.reload_timer_definitions().await;
    Ok(())
}

async fn patch_boss(
    app_handle: &AppHandle,
    service: &ServiceHandle,
    boss_id: String,
    file_path: String,
    patch: impl FnOnce(&mut BossEncounterDefinition),
) -> Result<(), String> {
    area_at(app_handle, &file_path)?.edit(|area| area.change_boss(&boss_id, patch))?;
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
    patch_boss(&app_handle, &service, boss_id, file_path, |b| b.notes = notes).await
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
    patch_boss(&app_handle, &service, boss_id, file_path, |b| b.maps = maps).await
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

/// Timer preferences are folded in. Bundled areas: what the player changed, whole, plus bundled timers with prefs;
/// user areas: everything.
#[tauri::command]
pub async fn export_encounter_toml(
    app_handle: AppHandle,
    boss_id: Option<String>,
    file_path: String,
) -> Result<ExportResult, String> {
    let area = area_at(&app_handle, &file_path)?;
    let is_bundled = area.is_bundled();
    let prefs = load_timer_preferences()?;
    let mut bosses = area.edit(|area| area.own_items())?;
    let (base, only) = match is_bundled {
        true => (area.bundled(), boss_id.as_deref()),
        false => (bosses.clone(), None),
    };
    super::timer_prefs_edit::fold_prefs_for_export(&mut bosses, &base, &prefs, only);

    if let Some(ref id) = boss_id {
        bosses.retain(|b| b.id == *id);
        if bosses.is_empty() {
            return Err("No custom definitions to export for this boss".to_string());
        }
    }

    if bosses.is_empty() {
        return Err("No custom definitions to export".to_string());
    }

    let area = Layers::read(area.entry.all_files()).area;
    let config = BossConfig {
        version: baras_engine::dsl::ENCOUNTER_DSL_VERSION,
        area,
        bosses,
    };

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
        baras_engine::atomic_write::write_atomic(&path, content.as_bytes())
            .map(|()| true)
            .map_err(|e| format!("Failed to write file: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_import_encounter(
    app_handle: AppHandle,
    toml_content: String,
    target_file_path: Option<String>,
) -> Result<ImportPreview, String> {
    let target = target_file_path.map(|path| area_at(&app_handle, &path)).transpose()?;
    let is_new_area = target.is_none();
    let existing = target
        .as_ref()
        .map(|area| Layers::read(area.entry.all_files()))
        .unwrap_or_default();
    let config = existing
        .on_top(&toml_content)
        .map_err(|e| format!("Invalid TOML: {}", e))?;

    let source_area_name = config.area.as_ref().map(|a| a.name.clone());

    let mut errors: Vec<String> = config
        .problems
        .iter()
        .map(|p| match p.line {
            Some(line) => format!("Line {line}, {}: {}", p.item, p.message),
            None => format!("{}: {}", p.item, p.message),
        })
        .collect();
    if config.bosses.is_empty() && errors.is_empty() {
        errors.push("No boss definitions found in file".to_string());
    }

    if let Some(source_area) = config.area.as_ref()
        && let Some(target_area) = existing.area.as_ref()
        && source_area.area_id != 0
        && target_area.area_id != 0
        && source_area.area_id != target_area.area_id
    {
        errors.push(format!(
            "Area mismatch: source is \"{}\" (ID {}) but target is \"{}\" (ID {})",
            source_area.name, source_area.area_id, target_area.name, target_area.area_id,
        ));
    }
    let existing_bosses = existing.bosses;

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
    let target = target_file_path.map(|path| area_at(&app_handle, &path)).transpose()?;
    let existing = target
        .as_ref()
        .map(|area| Layers::read(area.entry.all_files()))
        .unwrap_or_default();
    let mut imported = existing
        .on_top(&toml_content)
        .map_err(|e| format!("Invalid TOML: {}", e))?;
    if let Some(problem) = imported.problems.first() {
        return Err(format!("{}: {}", problem.item, problem.message));
    }
    if imported.bosses.is_empty() {
        return Err("No boss definitions found".to_string());
    }

    match target {
        None => {
            let area = imported
                .area
                .as_ref()
                .ok_or("Import file has no [area] header, so a new area cannot be created")?;
            if let Some(existing) = area_index(&app_handle)?.get(&area.area_id) {
                return Err(format!(
                    "{} is already there. Import into that area instead.",
                    existing.name
                ));
            }
            let filename = area_file_name(&area.name)?;
            let file_path = ensure_user_dir()?.join(&filename);
            if file_path.exists() {
                return Err(format!("{filename} already exists. Import into that area instead."));
            }
            write_file(&file_path, &toml_content)?;
        }
        Some(area) => {
            if area.is_bundled() {
                // Bundled area: cosmetic values become preferences, structural edits are laid on top below
                let history = bundled_encounters_dir(&app_handle)
                    .and_then(|d| TimerHistory::load(&d.join(TIMER_HISTORY_FILE)).ok())
                    .unwrap_or_default();
                let mut prefs = load_timer_preferences()?;
                let bundled = area.bundled();
                if super::timer_prefs_edit::split_import(&mut imported.bosses, &bundled, &history, &mut prefs) > 0 {
                    if let Some(prefs_path) = timer_preferences_file() {
                        super::timer_prefs_edit::backup_before_import(&prefs_path)?;
                    }
                    save_timer_preferences(&prefs)?;
                }
            }
            area.edit(|area| {
                let path = area.import_file();
                Ok(super::timer_prefs_edit::backup_before_import(&path))
            })??;
            area.edit(|area| area.add(&imported.bosses))?;
        }
    }

    let _ = service.reload_timer_definitions().await;
    Ok(())
}

#[cfg(test)]
#[path = "encounters_tests.rs"]
mod tests;
