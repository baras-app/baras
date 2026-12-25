//! Bundled definitions are read-only; user edits live in `definitions/effects.toml`
//! as sparse overrides of bundled effects or full custom definitions (`UserEffects`).

use std::collections::HashMap;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use baras_engine::effects::catalogue::Catalogue;
use baras_engine::effects::{
    DefinitionConfig, DefinitionSet, EFFECTS_DSL_VERSION, UserEffects, eq_ignoring_toggles, parse_effect_definitions,
};
use baras_types::{EffectDefinition, EffectImportDiff, EffectImportPreview, EffectListItem};

use crate::service::{ServiceHandle, load_bundled_effects, load_catalogue};

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

const NO_TRIGGER_ERR: &str = "Trigger must be set before saving";

/// A load failure is an error, never an empty set: saving over it would wipe the file.
fn load_effects(app_handle: &AppHandle) -> Result<(DefinitionSet, UserEffects), String> {
    load_effects_with_catalogue(app_handle, &load_catalogue(app_handle))
}

pub(crate) fn load_effects_with_catalogue(
    app_handle: &AppHandle,
    catalogue: &Catalogue,
) -> Result<(DefinitionSet, UserEffects), String> {
    let bundled = load_bundled_effects(app_handle, catalogue);
    let user = match baras_core::paths::user_effects_file() {
        Some(p) => UserEffects::load(&p, &bundled).map_err(|e| e.to_string())?,
        None => UserEffects::default(),
    };
    Ok((bundled, user))
}

pub(crate) fn save_user_effects(user: &UserEffects) -> Result<(), String> {
    let path = baras_core::paths::user_effects_file().ok_or("Cannot determine user effects path")?;
    user.save(&path).map_err(|e| e.to_string())
}

fn upsert(user: &mut UserEffects, def: &EffectDefinition, bundled: &DefinitionSet) -> Result<(), String> {
    user.upsert(def, bundled.get(&def.id)).map_err(|e| e.to_string())
}

/// A bundled effect only counts as overridden when it differs beyond the toggles
fn list_item(def: &EffectDefinition, bundled: &DefinitionSet, catalogue: &Catalogue) -> EffectListItem {
    let mut item = match bundled.get(&def.id) {
        Some(b) => EffectListItem::from_definition(def, !eq_ignoring_toggles(def, b), true),
        None => EffectListItem::from_definition(def, true, false),
    };
    item.is_catalogue = catalogue.contains(&def.id);
    item
}

// ─────────────────────────────────────────────────────────────────────────────
// Tauri Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_effect_definitions(app_handle: AppHandle) -> Result<Vec<EffectListItem>, String> {
    let catalogue = load_catalogue(&app_handle);
    let (bundled, user) = load_effects_with_catalogue(&app_handle, &catalogue)?;
    Ok(user
        .apply(&bundled)
        .iter()
        .map(|e| list_item(e, &bundled, &catalogue))
        .collect())
}

#[tauri::command]
pub async fn get_effect_definition(app_handle: AppHandle, effect_id: String) -> Result<EffectListItem, String> {
    let catalogue = load_catalogue(&app_handle);
    let (bundled, user) = load_effects_with_catalogue(&app_handle, &catalogue)?;
    user.apply(&bundled)
        .get(&effect_id)
        .map(|e| list_item(e, &bundled, &catalogue))
        .ok_or_else(|| format!("Effect '{effect_id}' not found"))
}

/// Bundled effects store only the changed fields
#[tauri::command]
pub async fn update_effect_definition(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect: EffectListItem,
) -> Result<(), String> {
    if !effect.has_valid_trigger() {
        return Err(NO_TRIGGER_ERR.to_string());
    }

    let (bundled, mut user) = load_effects(&app_handle)?;
    upsert(&mut user, &effect.to_definition(), &bundled)?;
    save_user_effects(&user)?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

/// One save, one reload
#[tauri::command]
pub async fn set_effect_toggles(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect_ids: Vec<String>,
    enabled: Option<bool>,
    audio: Option<bool>,
) -> Result<(), String> {
    let (bundled, mut user) = load_effects(&app_handle)?;
    let merged = user.apply(&bundled);
    for id in &effect_ids {
        let Some(mut def) = merged.get(id).cloned() else {
            continue;
        };
        if let Some(v) = enabled {
            def.enabled = v;
        }
        if let Some(v) = audio {
            def.audio.enabled = v;
        }
        upsert(&mut user, &def, &bundled)?;
    }
    save_user_effects(&user)?;

    let _ = service.reload_effect_definitions().await;
    Ok(())
}

#[tauri::command]
pub async fn create_effect_definition(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    mut effect: EffectListItem,
) -> Result<EffectListItem, String> {
    if !effect.has_valid_trigger() {
        return Err(NO_TRIGGER_ERR.to_string());
    }

    if effect.id.is_empty() {
        effect.id = baras_engine::dsl::slugify(&effect.name);
    }

    let (bundled, mut user) = load_effects(&app_handle)?;
    if bundled.get(&effect.id).is_some() || user.contains(&effect.id) {
        return Err(format!("Effect with ID '{}' already exists", effect.id));
    }

    upsert(&mut user, &effect.to_definition(), &bundled)?;
    save_user_effects(&user)?;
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
    let catalogue = load_catalogue(&app_handle);
    let (bundled, mut user) = load_effects_with_catalogue(&app_handle, &catalogue)?;
    let stays_on = catalogue.contains(&effect_id) && user.apply(&bundled).get(&effect_id).is_some_and(|e| e.enabled);
    if !user.remove(&effect_id) && bundled.get(&effect_id).is_none() {
        return Err(format!("Effect '{}' not found", effect_id));
    }
    if let Some(entry) = bundled.get(&effect_id).filter(|_| stays_on) {
        let mut on = entry.clone();
        on.enabled = true;
        upsert(&mut user, &on, &bundled)?;
    }
    save_user_effects(&user)?;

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

fn parse_import(toml_content: &str) -> Result<DefinitionConfig, String> {
    parse_effect_definitions(toml_content).map_err(|e| format!("Failed to read the file: {e}"))
}

#[tauri::command]
pub async fn preview_import_effects(
    app_handle: AppHandle,
    toml_content: String,
) -> Result<EffectImportPreview, String> {
    let config = parse_import(&toml_content)?;
    let mut errors = Vec::new();

    if config.effects.is_empty() {
        errors.push("No effects found in file".to_string());
    }

    let (bundled, user) = load_effects(&app_handle)?;
    let current = user.apply(&bundled);
    let imported_ids: std::collections::HashSet<&str> = config.effects.iter().map(|e| e.id.as_str()).collect();

    let (mut effects_to_replace, mut effects_to_add) = (Vec::new(), Vec::new());
    for effect in &config.effects {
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
    let config = parse_import(&toml_content)?;
    let (bundled, mut user) = load_effects(&app_handle)?;
    for imported in &config.effects {
        upsert(&mut user, imported, &bundled)?;
    }
    save_user_effects(&user)?;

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

fn get_icon_name_mapping(app_handle: &AppHandle) -> Option<&Mutex<HashMap<u64, String>>> {
    Some(ICON_NAME_CACHE.get_or_init(|| {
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

        let csv_path = icons_dir.join("icons.csv");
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

/// Talents have no ability ID in the icon map.
#[tauri::command]
pub async fn get_icon_by_name(app_handle: AppHandle, name: String) -> Result<String, String> {
    icon_data_url(&app_handle, &name)
}

fn icon_data_url(app_handle: &AppHandle, icon_name: &str) -> Result<String, String> {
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

    let zip_path = icons_dir.join("icons.zip");
    let cache = ICON_PNG_CACHE.get_or_init(|| {
        let mut map = HashMap::new();
        let Ok(file) = std::fs::File::open(&zip_path) else {
            return map;
        };
        let Ok(mut archive) = ZipArchive::new(std::io::BufReader::new(file)) else {
            return map;
        };
        for i in 0..archive.len() {
            if let Ok(mut entry) = archive.by_index(i)
                && let Ok(name) = entry.name().map(|n| n.to_string())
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

    let lookup_key = format!("{icon_name}.png");
    if let Some(png_data) = cache.get(&lookup_key) {
        use base64::Engine;
        let base64_data = base64::engine::general_purpose::STANDARD.encode(png_data);
        return Ok(format!("data:image/png;base64,{}", base64_data));
    }

    Err(format!("Icon '{}' not found in icons.zip", icon_name))
}
