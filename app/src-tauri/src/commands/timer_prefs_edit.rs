//! Editor saves of bundled timers: cosmetic fields go to the player's preferences, so the timer
//! itself keeps following the bundled definition

use std::path::Path;

use baras_core::boss::{BossTimerDefinition, load_bosses_from_file};
use baras_core::timers::{COSMETIC_FIELDS, TimerPreference, TimerPreferences, boss_timer_key};
use tauri::State;

use super::encounters::{load_timer_preferences, save_timer_preferences};
use crate::service::ServiceHandle;

/// Store the cosmetic fields of `edited` that differ from its bundled `base` as the preference at
/// `key`; fields equal to `base` clear theirs. A timer the player added (no base) keeps its cosmetic
/// fields on its own definition
pub(crate) fn apply_timer_edit_prefs(
    prefs: &mut TimerPreferences,
    key: &str,
    base: Option<&BossTimerDefinition>,
    edited: &BossTimerDefinition,
) {
    let Some(base) = base else { return };
    let mut pref = prefs.get(key).cloned().unwrap_or_default();
    pref.replace_cosmetic(&TimerPreference::from_diff(base, edited));
    prefs.set(key.to_string(), pref);
}

/// Hand new preferences to the live timer manager
pub(super) async fn push_to_session(service: &ServiceHandle, prefs: TimerPreferences) {
    if let Some(session) = service.shared.session.read().await.as_ref() {
        let session = session.read().await;
        if let Some(timer_mgr) = session.timer_manager()
            && let Ok(mut mgr) = timer_mgr.lock()
        {
            mgr.set_preferences(prefs);
        }
    }
}

/// Drop one cosmetic preference of a timer: it follows the bundled value again
#[tauri::command]
pub async fn reset_timer_preference_field(
    service: State<'_, ServiceHandle>,
    boss_id: String,
    file_path: String,
    timer_id: String,
    field: String,
) -> Result<(), String> {
    if !COSMETIC_FIELDS.contains(&field.as_str()) {
        return Err(format!("Not a timer preference: {field}"));
    }
    let boss = load_bosses_from_file(Path::new(&file_path))?
        .into_iter()
        .find(|b| b.id == boss_id)
        .ok_or_else(|| format!("Boss '{boss_id}' not found"))?;
    let key = boss_timer_key(&boss.area_name, &boss.name, &timer_id);
    let mut prefs = load_timer_preferences();
    let Some(mut pref) = prefs.get(&key).cloned() else {
        return Ok(());
    };
    pref.clear_field(&field);
    prefs.set(key, pref);
    save_timer_preferences(&prefs)?;
    push_to_session(&service, prefs).await;
    let _ = service.reload_timer_definitions().await;
    Ok(())
}
