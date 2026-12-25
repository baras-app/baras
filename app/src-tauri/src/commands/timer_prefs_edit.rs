//! Editor saves of bundled timers: cosmetic fields go to the player's preferences, so the timer
//! itself keeps following the bundled definition

use std::path::Path;

use baras_core::timer_prefs_migration::split_timer;
use baras_engine::dsl::load_bosses_from_file;
use baras_engine::timers::history::TimerHistory;
use baras_engine::timers::{COSMETIC_FIELDS, TimerPreference, TimerPreferences, boss_timer_key};
use baras_types::{BossEncounterDefinition, BossTimerDefinition};
use tauri::State;

use super::encounters::{load_file_with_custom, load_timer_preferences, save_timer_preferences};
use crate::service::ServiceHandle;

/// An on/off switch as a preference: only when it differs. Without a `base` the player's own definition holds it
pub(super) fn switch(edited: bool, base: Option<bool>) -> Option<bool> {
    base.is_some_and(|base| base != edited).then_some(edited)
}

/// Fields equal to `base` clear theirs. A timer the player added (no base) keeps its cosmetic
/// fields on its own definition
pub(crate) fn apply_timer_edit_prefs(
    prefs: &mut TimerPreferences,
    key: &str,
    base: Option<&BossTimerDefinition>,
    edited: &BossTimerDefinition,
) {
    let mut pref = prefs.get(key).cloned().unwrap_or_default();
    pref.enabled = switch(edited.enabled, base.map(|b| b.enabled));
    pref.audio_enabled = switch(edited.audio.enabled, base.map(|b| b.audio.enabled));
    if let Some(base) = base {
        pref.replace_cosmetic(&TimerPreference::from_diff(base, edited));
    }
    prefs.set(key.to_string(), pref);
}

#[tauri::command]
pub async fn reset_timer_preference_fields(
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    timer_id: String,
    fields: Vec<String>,
) -> Result<(), String> {
    if let Some(field) = fields.iter().find(|f| !COSMETIC_FIELDS.contains(&f.as_str())) {
        return Err(format!("Not a timer preference: {field}"));
    }
    let boss = load_bosses_from_file(Path::new(&file_path))?
        .into_iter()
        .find(|b| b.id == boss_id)
        .ok_or_else(|| format!("Boss '{boss_id}' not found"))?;
    let key = boss_timer_key(&boss.area_name, &boss.name, &timer_id);
    let mut prefs = load_timer_preferences()?;
    let Some(mut pref) = prefs.get(&key).cloned() else {
        return Ok(());
    };
    for field in &fields {
        pref.clear_field(field);
    }
    prefs.set(key, pref);
    save_timer_preferences(&prefs)?;
    let _ = service.reload_timer_definitions().await;
    Ok(())
}

/// Every boss of the area without a `boss_id`. On covers only timers with a sound picked; off covers all.
/// Returns how many timers changed
#[tauri::command]
pub async fn set_timer_sounds(
    service: State<'_, ServiceHandle>,
    file_path: String,
    boss_id: Option<String>,
    on: bool,
) -> Result<usize, String> {
    let bosses = load_file_with_custom(Path::new(&file_path))?;
    let mut prefs = load_timer_preferences()?;
    let mut changed = 0;
    for boss in bosses
        .iter()
        .map(|b| &b.boss)
        .filter(|b| boss_id.as_ref().is_none_or(|id| b.id == *id))
    {
        for timer in &boss.timers {
            let key = boss_timer_key(&boss.area_name, &boss.name, &timer.id);
            let mut shown = timer.clone();
            if let Some(pref) = prefs.get(&key) {
                pref.apply_to(&mut shown);
                shown.audio.enabled = pref.audio_enabled.unwrap_or(shown.audio.enabled);
            }
            if shown.audio.enabled != on && (!on || shown.audio.file.is_some()) {
                let mut pref = prefs.get(&key).cloned().unwrap_or_default();
                pref.audio_enabled = switch(on, Some(timer.audio.enabled));
                prefs.set(key, pref);
                changed += 1;
            }
        }
    }
    if changed > 0 {
        save_timer_preferences(&prefs)?;
        let _ = service.reload_timer_definitions().await;
    }
    Ok(changed)
}

// ═══════════════════════════════════════════════════════════════════════════
// Export / import
// ═══════════════════════════════════════════════════════════════════════════

/// Role visibility is the player's own and stays out of exports
fn apply_for_export(pref: &TimerPreference, t: &mut BossTimerDefinition) {
    pref.apply_to(t);
    if let Some(v) = pref.enabled {
        t.enabled = v;
    }
    if let Some(v) = pref.audio_enabled {
        t.audio.enabled = v;
    }
}

/// Every other timer of `bosses` (only `boss_id` when given) with a preference is added whole
pub(crate) fn fold_prefs_for_export(
    exported: &mut Vec<BossEncounterDefinition>,
    bosses: &[BossEncounterDefinition],
    prefs: &TimerPreferences,
    boss_id: Option<&str>,
) {
    for boss in bosses.iter().filter(|b| boss_id.is_none_or(|id| b.id == id)) {
        for timer in &boss.timers {
            let Some(pref) = prefs.get(&boss_timer_key(&boss.area_name, &boss.name, &timer.id)) else {
                continue;
            };
            let mut with_pref = timer.clone();
            apply_for_export(pref, &mut with_pref);
            let in_export = exported
                .iter()
                .any(|b| b.id == boss.id && b.timers.iter().any(|t| t.id == timer.id));
            // a preference that changes nothing would ship a copy that pins the timer on older builds
            if with_pref == *timer && !in_export {
                continue;
            }
            let entry = match exported.iter().position(|b| b.id == boss.id) {
                Some(i) => &mut exported[i],
                None => {
                    exported.push(BossEncounterDefinition {
                        id: boss.id.clone(),
                        name: boss.name.clone(),
                        ..Default::default()
                    });
                    exported.last_mut().expect("just pushed")
                }
            };
            match entry.timers.iter_mut().find(|t| t.id == timer.id) {
                Some(copy) => apply_for_export(pref, copy),
                None => entry.timers.push(with_pref),
            }
        }
    }
}

/// Like the migration: cosmetic values become preferences, and only timers with a structural edit
/// no version ever shipped stay in `imported`. Returns the timers that set preferences
pub(crate) fn split_import(
    imported: &mut [BossEncounterDefinition],
    bundled: &[BossEncounterDefinition],
    history: &TimerHistory,
    prefs: &mut TimerPreferences,
) -> usize {
    let mut set = 0;
    for boss in imported.iter_mut() {
        let Some(base_boss) = bundled.iter().find(|b| b.id == boss.id) else {
            continue;
        };
        boss.timers.retain(|t| {
            let Some(base) = base_boss.timers.iter().find(|b| b.id == t.id) else {
                return true;
            };
            let split = split_timer(&base_boss.id, t, Some(base), history);
            if !split.prefs.is_empty() {
                let key = boss_timer_key(&base_boss.area_name, &base_boss.name, &t.id);
                let mut pref = split.prefs;
                if let Some(old) = prefs.get(&key) {
                    pref.fill_unset(old);
                }
                prefs.set(key, pref);
                set += 1;
            }
            split.keep_copy
        });
    }
    set
}

/// None when the file does not exist
pub(crate) fn backup_before_import(path: &Path) -> Result<Option<std::path::PathBuf>, String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Ok(None);
    };
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let backup = (0..)
        .map(|n| match n {
            0 => path.with_file_name(format!("{name}.pre-import-{secs}.bak")),
            n => path.with_file_name(format!("{name}.pre-import-{secs}-{n}.bak")),
        })
        .find(|p| !p.exists())
        .expect("unbounded");
    baras_engine::atomic_write::write_atomic(&backup, &bytes)
        .map_err(|e| format!("Failed to back up {}: {e}", path.display()))?;
    Ok(Some(backup))
}

// ═══════════════════════════════════════════════════════════════════════════
// One-time notice
// ═══════════════════════════════════════════════════════════════════════════

/// Once: the notice file is renamed aside when read
#[tauri::command]
pub async fn take_timer_prefs_notice() -> Result<Option<serde_json::Value>, String> {
    let Some(dir) = baras_core::paths::data_dir() else {
        return Ok(None);
    };
    let path = dir.join(crate::service::TIMER_PREFS_NOTICE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    std::fs::rename(&path, path.with_extension("shown.json")).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_str(&text).ok())
}
