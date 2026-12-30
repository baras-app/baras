//! Bundled definitions are read-only; user edits live in `definitions/effects.toml`
//! as sparse overrides of bundled effects or full custom definitions (`UserEffects`).

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use baras_engine::effects::{
    DefinitionConfig, DefinitionSet, EFFECTS_DSL_VERSION, UserEffects, eq_ignoring_toggles, parse_effect_definitions,
    upgraded_import,
};
use baras_engine::game_data::{internal_name, model_ability_name};
use baras_types::{
    EffectAlert, EffectBulkEdit, EffectDefinition, EffectImportDiff, EffectImportPreview, EffectListItem,
};

use crate::service::{ServiceHandle, edit_user_effects, load_bundled_effects, load_user_effects};

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

/// A load failure is an error, never an empty set: saving over it would wipe the file.
fn load_effects(app_handle: &AppHandle) -> Result<(DefinitionSet, UserEffects), String> {
    let bundled = load_bundled_effects(app_handle);
    let user = match baras_core::paths::user_effects_file() {
        Some(p) => load_user_effects(&p, &bundled).map_err(|e| e.to_string())?,
        None => UserEffects::default(),
    };
    Ok((bundled, user))
}

fn edit_effects<T>(
    app_handle: &AppHandle,
    change: impl FnOnce(&mut UserEffects, &DefinitionSet) -> Result<T, String>,
) -> Result<T, String> {
    let path = baras_core::paths::user_effects_file().ok_or("Cannot determine user effects path")?;
    let bundled = load_bundled_effects(app_handle);
    edit_user_effects(&path, &bundled, |user| change(user, &bundled))
}

fn upsert(user: &mut UserEffects, def: &EffectDefinition, bundled: &DefinitionSet) -> Result<(), String> {
    user.upsert(def, bundled.get(&def.id)).map_err(|e| e.to_string())
}

/// A bundled effect only counts as overridden when it differs beyond the toggles
fn list_item(def: &EffectDefinition, bundled: &DefinitionSet) -> EffectListItem {
    match bundled.get(&def.id) {
        Some(b) => EffectListItem::from_definition(def, !eq_ignoring_toggles(def, b), Some(b)),
        None => EffectListItem::from_definition(def, true, None),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tauri Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_effect_definitions(app_handle: AppHandle) -> Result<Vec<EffectListItem>, String> {
    let (bundled, user) = load_effects(&app_handle)?;
    Ok(user.apply(&bundled).iter().map(|e| list_item(e, &bundled)).collect())
}

/// Bundled effects store only the changed fields
#[tauri::command]
pub async fn update_effect_definition(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect: EffectListItem,
) -> Result<(), String> {
    if let Some(problem) = effect.save_problem() {
        return Err(problem.to_string());
    }

    edit_effects(&app_handle, |user, bundled| {
        upsert(user, &effect.to_definition(), bundled)
    })?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

/// One save, one reload
#[tauri::command]
pub async fn edit_effects_in_bulk(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect_ids: Vec<String>,
    edit: EffectBulkEdit,
) -> Result<(), String> {
    edit_effects(&app_handle, |user, bundled| {
        let merged = user.apply(bundled);
        for id in &effect_ids {
            let Some(mut def) = merged.get(id).cloned() else {
                continue;
            };
            if let Some(v) = edit.enabled {
                def.enabled = v;
            }
            if let Some(v) = edit.audio {
                if def.audio.enabled && !v {
                    // Keeps the sound it had without naming one, for when it is switched on again
                    def.alerts = def.audio.live_alerts(&def.alerts, def.is_alert);
                }
                def.audio.enabled = v && def.alerts.iter().any(EffectAlert::is_audible);
            }
            if let Some(targets) = &edit.display_targets {
                def.display_targets = targets.clone();
            }
            upsert(user, &def, bundled)?;
        }
        Ok(())
    })?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

#[tauri::command]
pub async fn create_effect_definition(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    mut effect: EffectListItem,
) -> Result<EffectListItem, String> {
    if let Some(problem) = effect.save_problem() {
        return Err(problem.to_string());
    }

    if effect.id.is_empty() {
        effect.id = baras_engine::dsl::slugify(&effect.name);
    }

    edit_effects(&app_handle, |user, bundled| {
        if bundled.get(&effect.id).is_some() || user.contains(&effect.id) {
            return Err(format!("Effect with ID '{}' already exists", effect.id));
        }
        upsert(user, &effect.to_definition(), bundled)
    })?;
    effect.is_user_override = true;

    let _ = service.reload_effect_definitions().await;
    Ok(effect)
}

/// A user override of bundled reverts to bundled
#[tauri::command]
pub async fn delete_effect_definition(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect_id: String,
) -> Result<(), String> {
    edit_effects(&app_handle, |user, bundled| {
        if !user.remove(&effect_id) && bundled.get(&effect_id).is_none() {
            return Err(format!("Effect '{}' not found", effect_id));
        }
        Ok(())
    })?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Export/Import Commands
// ─────────────────────────────────────────────────────────────────────────────

/// `effect_id` exports only that effect; otherwise all.
#[tauri::command]
pub async fn export_effects_toml(app_handle: AppHandle, effect_ids: Option<Vec<String>>) -> Result<String, String> {
    let (bundled, user) = load_effects(&app_handle)?;
    // No ids: the user's own definitions, minus toggle-only overrides (the list
    // shows those built-ins as unmodified). With ids: those effects as they
    // stand, built-ins included
    let effects: Vec<EffectDefinition> = match &effect_ids {
        None => user
            .resolve(&bundled)
            .into_iter()
            .filter(|def| bundled.get(&def.id).is_none_or(|b| !eq_ignoring_toggles(def, b)))
            .collect(),
        Some(ids) => {
            let merged = user.apply(&bundled);
            ids.iter().filter_map(|id| merged.get(id).cloned()).collect()
        }
    };
    if effects.is_empty() {
        return Err(match effect_ids {
            Some(_) => "No matching effect definitions to export".to_string(),
            None => "No custom effect definitions to export".to_string(),
        });
    }

    let config = DefinitionConfig {
        version: EFFECTS_DSL_VERSION,
        effects,
    };
    toml::to_string_pretty(&config).map_err(|e| format!("Failed to serialize effects: {}", e))
}

fn parse_import(toml_content: &str, bundled: &DefinitionSet) -> Result<Vec<EffectDefinition>, String> {
    let config = parse_effect_definitions(toml_content).map_err(|e| format!("Failed to read the file: {e}"))?;
    Ok(upgraded_import(config, bundled))
}

#[tauri::command]
pub async fn preview_import_effects(
    app_handle: AppHandle,
    toml_content: String,
) -> Result<EffectImportPreview, String> {
    let (bundled, user) = load_effects(&app_handle)?;
    let imported = parse_import(&toml_content, &bundled)?;
    let mut errors = Vec::new();

    if imported.is_empty() {
        errors.push("No effects found in file".to_string());
    }

    let current = user.apply(&bundled);
    let imported_ids: std::collections::HashSet<&str> = imported.iter().map(|e| e.id.as_str()).collect();

    let (mut effects_to_replace, mut effects_to_add) = (Vec::new(), Vec::new());
    for effect in &imported {
        let diff = EffectImportDiff {
            id: effect.id.clone(),
            name: effect.name.clone(),
            display_targets: effect.display_targets.clone(),
        };
        if current.get(&effect.id).is_some() {
            effects_to_replace.push(diff);
        } else {
            effects_to_add.push(diff);
        }
    }

    let effects_unchanged = current.iter().filter(|e| !imported_ids.contains(e.id.as_str())).count();

    Ok(EffectImportPreview {
        effects_to_replace,
        effects_to_add,
        effects_unchanged,
        errors,
    })
}

#[tauri::command]
pub async fn import_effects_toml(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    toml_content: String,
) -> Result<(), String> {
    edit_effects(&app_handle, |user, bundled| {
        parse_import(&toml_content, bundled)?
            .iter()
            .try_for_each(|imported| upsert(user, imported, bundled))
    })?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Icon Preview
// ─────────────────────────────────────────────────────────────────────────────

use std::io::Read;
use std::sync::Mutex;
use zip::ZipArchive;

static ICON_NAME_CACHE: std::sync::OnceLock<Mutex<HashMap<u64, String>>> = std::sync::OnceLock::new();

/// Lowercase filename → PNG bytes
static ICON_PNG_CACHE: std::sync::OnceLock<HashMap<String, Vec<u8>>> = std::sync::OnceLock::new();

fn icons_dir(app_handle: &AppHandle) -> PathBuf {
    app_handle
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
        })
}

fn get_icon_name_mapping(app_handle: &AppHandle) -> Option<&Mutex<HashMap<u64, String>>> {
    Some(ICON_NAME_CACHE.get_or_init(|| {
        let csv_path = icons_dir(app_handle).join("icons.csv");
        let mut map = HashMap::new();

        if let Ok(content) = std::fs::read_to_string(&csv_path) {
            for line in content.lines().skip(1) {
                let line = line.trim_start_matches('\u{feff}');
                if line.is_empty() || line.starts_with("ability_id") {
                    continue;
                }
                let parts: Vec<&str> = line.splitn(3, ',').collect();
                if parts.len() >= 3
                    && let Ok(ability_id) = parts[0].parse::<u64>()
                {
                    let icon_name = parts[2].trim().to_string();
                    if !icon_name.is_empty() {
                        map.insert(ability_id, icon_name);
                    }
                }
            }
        }

        Mutex::new(map)
    }))
}

/// As a data URL. `icon` is the file name in icons.zip without `.png`, in any case
fn icon_data_url(app_handle: &AppHandle, icon: &str) -> Result<String, String> {
    let cache = ICON_PNG_CACHE.get_or_init(|| {
        let mut map = HashMap::new();
        let Ok(file) = std::fs::File::open(icons_dir(app_handle).join("icons.zip")) else {
            return map;
        };
        let Ok(mut archive) = ZipArchive::new(std::io::BufReader::new(file)) else {
            return map;
        };
        for i in 0..archive.len() {
            if let Ok(mut entry) = archive.by_index(i)
                && let Ok(name) = entry.name().map(|n| n.to_lowercase())
                && name.ends_with(".png")
            {
                let mut data = Vec::new();
                if entry.read_to_end(&mut data).is_ok() {
                    map.insert(name, data);
                }
            }
        }
        map
    });

    let Some(png_data) = cache.get(&format!("{}.png", icon.to_lowercase())) else {
        return Err(format!("Icon '{icon}' not found in icons.zip"));
    };
    use base64::Engine;
    let base64_data = base64::engine::general_purpose::STANDARD.encode(png_data);
    Ok(format!("data:image/png;base64,{base64_data}"))
}

#[tauri::command]
pub async fn get_icon_preview(app_handle: AppHandle, ability_id: u64) -> Result<String, String> {
    let icon_name = {
        let cache = get_icon_name_mapping(&app_handle).ok_or("Failed to load icon mapping")?;
        let map = cache.lock().map_err(|_| "Lock poisoned")?;
        map.get(&ability_id).cloned()
    };
    let icon_name = icon_name.ok_or_else(|| format!("No icon mapping for ability {}", ability_id))?;
    icon_data_url(&app_handle, &icon_name)
}

/// Reads the file each time: only an open editor asks
#[tauri::command]
pub async fn get_ability_names(app_handle: AppHandle, ids: Vec<u64>) -> Vec<(u64, String)> {
    let content = std::fs::read_to_string(icons_dir(&app_handle).join("icons.csv")).unwrap_or_default();
    let mut names: HashMap<u64, String> = (content.lines())
        .filter_map(|line| {
            let (id, rest) = line.split_once(',')?;
            let id = id.parse().ok().filter(|id| ids.contains(id))?;
            Some((id, rest.rsplit_once(',')?.0.to_string()))
        })
        .collect();
    // Boss abilities without an icon are not in the file
    for id in ids {
        if let Entry::Vacant(entry) = names.entry(id)
            && let Some(name) = model_ability_name(id as i64).or_else(|| internal_name(id as i64))
        {
            entry.insert(name.to_string());
        }
    }
    names.into_iter().collect()
}

#[tauri::command]
pub async fn get_icon_by_name(app_handle: AppHandle, icon: String) -> Result<String, String> {
    icon_data_url(&app_handle, &icon)
}
