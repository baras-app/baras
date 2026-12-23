use serde::Serialize;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use baras_types::catalogue::{CatalogueRefresh, CatalogueView, OverlapChoice, TalentScanSummary};
use baras_types::history::OpenOutcome;

use crate::types::{AppConfig, MirrorAbility, OverlayStatus, OverlayType, SessionInfo};
use crate::utils::js_set;

// ─────────────────────────────────────────────────────────────────────────────
// Raw Tauri Bindings
// ─────────────────────────────────────────────────────────────────────────────

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = "listen")]
    pub async fn tauri_listen(event: &str, handler: &Closure<dyn FnMut(JsValue)>) -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "app"], js_name = "getVersion")]
    pub async fn get_version() -> JsValue;
}

// ─────────────────────────────────────────────────────────────────────────────
// Event Listeners
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Listener {
    unlisten: std::cell::RefCell<Option<js_sys::Function>>,
    unmounted: std::cell::Cell<bool>,
}

/// The handler runs outside the Dioxus runtime: write signals with `try_write`
/// and leave `spawn`, toasts and `Resource::restart` to an effect.
pub fn use_tauri_event(event: &'static str, handler: impl FnMut(JsValue) + 'static) {
    use dioxus::prelude::{use_drop, use_hook};
    let listener = use_hook(|| {
        let listener = std::rc::Rc::new(Listener::default());
        let registered = listener.clone();
        let closure = Closure::<dyn FnMut(JsValue)>::new(handler);
        wasm_bindgen_futures::spawn_local(async move {
            let unlisten = tauri_listen(event, &closure).await.dyn_into::<js_sys::Function>().ok();
            // JS owns the closure from here and frees it once unlistened
            let _ = closure.into_js_value();
            if registered.unmounted.get() {
                if let Some(f) = unlisten {
                    let _ = f.call0(&JsValue::NULL);
                }
            } else {
                *registered.unlisten.borrow_mut() = unlisten;
            }
        });
        listener
    });
    use_drop(move || {
        listener.unmounted.set(true);
        if let Some(f) = listener.unlisten.borrow_mut().take() {
            let _ = f.call0(&JsValue::NULL);
        }
    });
}

pub fn use_tauri_payload<T: serde::de::DeserializeOwned + 'static>(
    event: &'static str,
    mut handler: impl FnMut(T) + 'static,
) {
    use_tauri_event(event, move |ev| {
        if let Ok(payload) = js_sys::Reflect::get(&ev, &JsValue::from_str("payload"))
            && let Ok(parsed) = serde_wasm_bindgen::from_value(payload)
        {
            handler(parsed);
        }
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

fn build_args<T: Serialize + ?Sized>(key: &str, value: &T) -> JsValue {
    let args = serde_wasm_bindgen::to_value(value).unwrap_or(JsValue::NULL);
    let obj = js_sys::Object::new();
    js_set(&obj, key, &args);
    obj.into()
}

fn to_js<T: Serialize + ?Sized>(value: &T) -> JsValue {
    value
        .serialize(&serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true))
        .unwrap_or(JsValue::NULL)
}

/// Log ids are ~15 digits, well inside f64's exact range
fn js_set_entity_id(obj: &JsValue, entity_id: Option<i64>) {
    match entity_id {
        Some(id) => js_set(obj, "entityId", &JsValue::from_f64(id as f64)),
        None => js_set(obj, "entityId", &JsValue::NULL),
    }
}

fn from_js<T: serde::de::DeserializeOwned>(value: JsValue) -> Option<T> {
    serde_wasm_bindgen::from_value(value).ok()
}

/// Reads: a failure becomes NULL
async fn invoke(cmd: &str, args: JsValue) -> JsValue {
    try_invoke(cmd, args).await.unwrap_or(JsValue::NULL)
}

async fn try_invoke(cmd: &str, args: JsValue) -> Result<JsValue, String> {
    use js_sys::Promise;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or("No window")?;
    let tauri = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI__")).map_err(|_| "No __TAURI__")?;
    let core = js_sys::Reflect::get(&tauri, &JsValue::from_str("core")).map_err(|_| "No core")?;
    let invoke_fn = js_sys::Reflect::get(&core, &JsValue::from_str("invoke")).map_err(|_| "No invoke")?;
    let invoke_fn: js_sys::Function = invoke_fn.dyn_into().map_err(|_| "invoke not a function")?;

    let promise = invoke_fn
        .call2(&JsValue::NULL, &JsValue::from_str(cmd), &args)
        .map_err(|e| format!("invoke call failed: {:?}", e))?;
    let promise: Promise = promise.dyn_into().map_err(|_| "not a promise")?;

    let result = JsFuture::from(promise)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{:?}", e)));
    #[cfg(debug_assertions)]
    if let Ok(value) = &result {
        report_answer(&window, cmd, &args, value);
    }
    result
}

/// `just ui-record` captures the backend's answers for ui-check's fixture (Tauri's own invoke cannot be wrapped from a script)
#[cfg(debug_assertions)]
fn report_answer(window: &web_sys::Window, cmd: &str, args: &JsValue, value: &JsValue) {
    if let Ok(hook) = js_sys::Reflect::get(window, &JsValue::from_str("__uiRecordAnswer"))
        && let Ok(hook) = hook.dyn_into::<js_sys::Function>()
    {
        let _ = hook.call3(&JsValue::NULL, &JsValue::from_str(cmd), args, value);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Query Result Cache
// ─────────────────────────────────────────────────────────────────────────────

/// Results held for one encounter at a time; a persisted encounter never changes.
#[derive(Default)]
struct QueryCache {
    encounter: Option<u32>,
    /// Bumped on every invalidation so in-flight results from before it are dropped
    epoch: u32,
    results: std::collections::HashMap<String, JsValue>,
}

const MAX_CACHED_QUERIES: usize = 128;

thread_local! {
    static QUERY_CACHE: std::cell::RefCell<QueryCache> = Default::default();
}

/// Session changes (file load, combat end, directory switch) invalidate the cache
pub fn invalidate_query_cache() {
    QUERY_CACHE.with_borrow_mut(|c| {
        c.results.clear();
        c.epoch = c.epoch.wrapping_add(1);
    });
}

/// Live queries (`encounterIdx` null) always reach the backend
async fn invoke_query(cmd: &str, args: JsValue) -> JsValue {
    let encounter = js_sys::Reflect::get(&args, &JsValue::from_str("encounterIdx"))
        .ok()
        .and_then(|v| v.as_f64())
        .map(|v| v as u32);
    let key = js_sys::JSON::stringify(&args).ok().and_then(|s| s.as_string());
    let (Some(encounter), Some(key)) = (encounter, key) else {
        return invoke(cmd, args).await;
    };
    let key = format!("{cmd}{key}");

    let (hit, epoch) = QUERY_CACHE.with_borrow_mut(|c| {
        if c.encounter != Some(encounter) || c.results.len() >= MAX_CACHED_QUERIES {
            c.results.clear();
            c.encounter = Some(encounter);
        }
        (c.results.get(&key).cloned(), c.epoch)
    });
    if let Some(hit) = hit {
        return hit;
    }

    let result = invoke(cmd, args).await;
    if !result.is_null() {
        QUERY_CACHE.with_borrow_mut(|c| {
            if c.encounter == Some(encounter) && c.epoch == epoch {
                c.results.insert(key, result.clone());
            }
        });
    }
    result
}

// ─────────────────────────────────────────────────────────────────────────────
// Config Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_config() -> Option<AppConfig> {
    let result = invoke("get_config", JsValue::NULL).await;
    from_js(result)
}

async fn update_config(config: &AppConfig) -> Result<(), String> {
    try_invoke("update_config", build_args("config", config)).await?;
    Ok(())
}

pub async fn patch_config(change: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
    let mut config = get_config().await.ok_or("could not load the current settings")?;
    change(&mut config);
    update_config(&config).await
}

pub async fn set_web_overlay_enabled(enabled: bool) -> Result<(), String> {
    try_invoke("set_web_overlay_enabled", build_args("enabled", &enabled)).await?;
    Ok(())
}

pub async fn is_wayland_session() -> bool {
    let result = invoke("is_wayland_session", JsValue::NULL).await;
    from_js(result).unwrap_or(false)
}

pub async fn enable_screen_capture() -> Result<(), String> {
    try_invoke("enable_screen_capture", JsValue::NULL).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_overlay_status() -> Option<OverlayStatus> {
    let result = invoke("get_overlay_status", JsValue::NULL).await;
    from_js(result)
}

pub async fn list_system_fonts() -> Vec<String> {
    let result = invoke("list_system_fonts", JsValue::NULL).await;
    from_js(result).unwrap_or_default()
}

/// 1.0 is 100%
pub async fn set_ui_zoom(scale: f64) -> Result<(), String> {
    try_invoke("set_ui_zoom", build_args("scale", &scale)).await?;
    Ok(())
}

pub async fn review_tips() -> bool {
    invoke("review_tips", JsValue::NULL).await.as_bool().unwrap_or(false)
}

/// 5–30 FPS
pub async fn set_overlay_fps(fps: u8) -> Result<(), String> {
    try_invoke("set_overlay_fps", build_args("fps", &fps)).await?;
    Ok(())
}

pub async fn show_overlay(kind: OverlayType) -> bool {
    let result = invoke("show_overlay", build_args("kind", &kind)).await;
    result.as_bool().unwrap_or(false)
}

pub async fn hide_overlay(kind: OverlayType) -> bool {
    let result = invoke("hide_overlay", build_args("kind", &kind)).await;
    result.as_bool().unwrap_or(false)
}

pub async fn toggle_overlay(kind: OverlayType, currently_enabled: bool) -> bool {
    if currently_enabled {
        hide_overlay(kind).await
    } else {
        show_overlay(kind).await
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Operation Timer
// ─────────────────────────────────────────────────────────────────────────────

pub async fn start_operation_timer() -> Result<(), String> {
    try_invoke("start_operation_timer", JsValue::NULL).await.map(|_| ())
}

pub async fn stop_operation_timer() -> Result<(), String> {
    try_invoke("stop_operation_timer", JsValue::NULL).await.map(|_| ())
}

pub async fn reset_operation_timer() -> Result<(), String> {
    try_invoke("reset_operation_timer", JsValue::NULL).await.map(|_| ())
}

pub async fn show_all_overlays() -> bool {
    let result = invoke("show_all_overlays", JsValue::NULL).await;
    result.as_bool().unwrap_or(false) || result.is_array()
}

pub async fn hide_all_overlays() -> bool {
    let result = invoke("hide_all_overlays", JsValue::NULL).await;
    result.as_bool().unwrap_or(false)
}

pub async fn toggle_visibility(currently_visible: bool) -> bool {
    if currently_visible {
        hide_all_overlays().await
    } else {
        show_all_overlays().await
    }
}

pub async fn toggle_move_mode() -> Result<bool, String> {
    try_invoke("toggle_move_mode", JsValue::NULL)
        .await?
        .as_bool()
        .ok_or_else(|| "Unexpected response".to_string())
}

pub async fn toggle_raid_rearrange() -> Result<bool, String> {
    try_invoke("toggle_raid_rearrange", JsValue::NULL)
        .await?
        .as_bool()
        .ok_or_else(|| "Unexpected response".to_string())
}

pub async fn refresh_overlay_settings() -> bool {
    let result = invoke("refresh_overlay_settings", JsValue::NULL).await;
    result.as_bool().unwrap_or(false)
}

pub async fn reset_overlay_position(key: &str) -> Result<JsValue, String> {
    try_invoke("reset_overlay_position", build_args("key", key)).await
}

pub async fn reset_offscreen_overlays() -> Result<JsValue, String> {
    try_invoke("reset_offscreen_overlays", JsValue::NULL).await
}

pub async fn preview_overlay_settings(settings: &crate::types::OverlaySettings) -> bool {
    let result = invoke("preview_overlay_settings", build_args("settings", settings)).await;
    result.as_bool().unwrap_or(false)
}

pub async fn detect_raid_names() -> Result<(), String> {
    try_invoke("detect_raid_names", JsValue::NULL).await?;
    Ok(())
}

pub async fn clear_raid_registry() {
    let _ = invoke("clear_raid_registry", JsValue::NULL).await;
}

// ─────────────────────────────────────────────────────────────────────────────
// Session Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_session_info() -> Option<SessionInfo> {
    let result = invoke("get_session_info", JsValue::NULL).await;
    from_js(result)
}

pub async fn get_active_file() -> Option<String> {
    let result = invoke("get_active_file", JsValue::NULL).await;
    result.as_string()
}

pub async fn get_watching_status() -> bool {
    let result = invoke("get_watching_status", JsValue::NULL).await;
    from_js(result).unwrap_or(false)
}

pub async fn restart_watcher() -> Result<(), String> {
    try_invoke("restart_watcher", JsValue::NULL).await.map(|_| ())
}

pub async fn refresh_log_index() {
    let _ = invoke("refresh_log_index", JsValue::NULL).await;
}

// ─────────────────────────────────────────────────────────────────────────────
// Boss Notes Selection
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Deserialize)]
pub struct BossNotesInfo {
    pub id: String,
    pub name: String,
    pub has_notes: bool,
}

pub async fn get_area_bosses_for_notes() -> Vec<BossNotesInfo> {
    let result = invoke("get_area_bosses_for_notes", JsValue::NULL).await;
    from_js(result).unwrap_or_default()
}

pub async fn select_boss_notes(boss_id: &str) -> Result<(), String> {
    let args = js_sys::Object::new();
    js_set(&args, "bossId", &JsValue::from_str(boss_id));
    let result = invoke("select_boss_notes", args.into()).await;
    if result.is_null() || result.is_undefined() {
        Ok(())
    } else if let Some(err) = result.as_string() {
        Err(err)
    } else {
        Ok(())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Log Management Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_log_directory_size() -> u64 {
    let result = invoke("get_log_directory_size", JsValue::NULL).await;
    from_js(result).unwrap_or(0)
}

pub async fn get_log_file_count() -> usize {
    let result = invoke("get_log_file_count", JsValue::NULL).await;
    from_js(result).unwrap_or(0)
}

pub async fn get_log_files() -> Option<Vec<crate::types::LogFileInfo>> {
    from_js(invoke("get_log_files", JsValue::NULL).await)
}

pub async fn refresh_file_sizes() {
    let _ = invoke("refresh_file_sizes", JsValue::NULL).await;
}

// ─────────────────────────────────────────────────────────────────────────────
// File Browser Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn open_historical_file(path: &str) -> Result<OpenOutcome, String> {
    let result = try_invoke("open_historical_file", build_args("path", &path)).await?;
    Ok(from_js(result).unwrap_or(OpenOutcome::Parsing))
}

/// The backend emits `select-encounter` after the parse completes
pub async fn open_historical_encounter(path: &str, encounter_id: u64) -> Result<OpenOutcome, String> {
    let args = js_sys::Object::new();
    js_set(&args, "path", &JsValue::from_str(path));
    js_set(&args, "selectEncounter", &JsValue::from_f64(encounter_id as f64));
    let result = try_invoke("open_historical_file", args.into()).await?;
    Ok(from_js(result).unwrap_or(OpenOutcome::Parsing))
}

pub async fn resume_live_tailing() -> Result<(), String> {
    try_invoke("resume_live_tailing", JsValue::NULL).await?;
    Ok(())
}

pub async fn is_live_tailing() -> bool {
    let result = invoke("is_live_tailing", JsValue::NULL).await;
    from_js(result).unwrap_or(true)
}

// ─────────────────────────────────────────────────────────────────────────────
// Profile Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_profile_names() -> Vec<String> {
    let result = invoke("get_profile_names", JsValue::NULL).await;
    from_js(result).unwrap_or_default()
}

pub async fn get_active_profile() -> Option<String> {
    let result = invoke("get_active_profile", JsValue::NULL).await;
    from_js(result).unwrap_or(None)
}

pub async fn save_profile(name: &str) -> Result<(), String> {
    try_invoke("save_profile", build_args("name", &name)).await?;
    Ok(())
}

pub async fn load_profile(name: &str) -> Result<(), String> {
    try_invoke("load_profile", build_args("name", &name)).await?;
    Ok(())
}

pub async fn delete_profile(name: &str) -> Result<(), String> {
    try_invoke("delete_profile", build_args("name", &name)).await?;
    Ok(())
}

pub async fn rename_profile(old_name: &str, new_name: &str) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "oldName", &JsValue::from_str(old_name));
    js_set(&obj, "newName", &JsValue::from_str(new_name));
    try_invoke("rename_profile", obj.into()).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Profile Auto-Switch Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn set_profile_match(name: &str, rule: &baras_types::ProfileMatch) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "name", &JsValue::from_str(name));
    js_set(&obj, "rule", &to_js(rule));
    try_invoke("set_profile_match", obj.into()).await?;
    Ok(())
}

pub async fn set_default_profile(name: &str) -> Result<(), String> {
    try_invoke("set_default_profile", build_args("name", name)).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Dialog Helpers
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// App Info
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_app_version() -> String {
    get_version().await.as_string().unwrap_or_default()
}

// ─────────────────────────────────────────────────────────────────────────────
// URL Opening
// ─────────────────────────────────────────────────────────────────────────────

/// Linux uses the XDG portal (immutable distros), else tauri-plugin-opener
pub async fn open_url(url: &str) {
    let _ = try_invoke("open_url", build_args("url", &url)).await;
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter History
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_encounter_history() -> Option<Vec<crate::components::encounter_types::EncounterSummary>> {
    let result = invoke("get_encounter_history", JsValue::NULL).await;
    from_js(result)
}

pub async fn get_pull_history_overview(
    filter: &baras_types::history::PullFilter,
) -> Option<baras_types::history::PullHistoryOverview> {
    from_js(invoke("get_pull_history_overview", build_args("filter", filter)).await)
}

/// Progress arrives on the `history-backfill` event
pub async fn start_history_backfill(stale_only: bool) -> Result<(), String> {
    try_invoke("start_history_backfill", build_args("staleOnly", &stale_only)).await?;
    Ok(())
}

/// Stop a running backfill; a `Done { cancelled: true }` event follows
pub async fn cancel_history_backfill() -> Result<(), String> {
    try_invoke("cancel_history_backfill", JsValue::NULL).await?;
    Ok(())
}

pub async fn get_history_status() -> Option<baras_types::history::HistoryStatus> {
    from_js(invoke("get_history_status", JsValue::NULL).await)
}

pub async fn get_library() -> Option<Vec<baras_types::history::LibraryRow>> {
    from_js(invoke("get_library", JsValue::NULL).await)
}

// ─────────────────────────────────────────────────────────────────────────
// Characters
// ─────────────────────────────────────────────────────────────────────────

pub async fn get_character_roster() -> Option<baras_types::characters::CharacterRoster> {
    from_js(invoke("get_character_roster", JsValue::NULL).await)
}

/// `previous_key` when renaming; returns the stored key
pub async fn save_character(
    record: &baras_types::characters::CharacterRecord,
    previous_key: Option<&str>,
) -> Result<String, String> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "record",
        &serde_wasm_bindgen::to_value(record).map_err(|e| e.to_string())?,
    );
    js_set(
        &obj,
        "previousKey",
        &previous_key.map_or(JsValue::NULL, JsValue::from_str),
    );
    let result = try_invoke("save_character", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn delete_character(key: &str) -> Result<bool, String> {
    let result = try_invoke("delete_character", build_args("key", key)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn restore_character(key: &str) -> Result<bool, String> {
    let result = try_invoke("restore_character", build_args("key", key)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn get_lockout_reset_hour() -> Option<u8> {
    from_js(invoke("get_lockout_reset_hour", JsValue::NULL).await)
}

pub async fn set_lockout_reset_hour(hour: u8) -> Result<bool, String> {
    let result = try_invoke("set_lockout_reset_hour", build_args("hour", &hour)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn toggle_geared(key: &str, name: &str) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "key", &JsValue::from_str(key));
    js_set(&obj, "name", &JsValue::from_str(name));
    let result = try_invoke("toggle_geared", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn set_conquest(key: &str, done: bool) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "key", &JsValue::from_str(key));
    js_set(&obj, "done", &JsValue::from_bool(done));
    let result = try_invoke("set_conquest", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn add_manual_lock(key: &str, lock: &baras_types::characters::ManualLock) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "key", &JsValue::from_str(key));
    js_set(
        &obj,
        "lock",
        &serde_wasm_bindgen::to_value(lock).map_err(|e| e.to_string())?,
    );
    let result = try_invoke("add_manual_lock", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn clear_manual_lock(key: &str, operation: &str, tier: &str) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "key", &JsValue::from_str(key));
    js_set(&obj, "operation", &JsValue::from_str(operation));
    js_set(&obj, "tier", &JsValue::from_str(tier));
    let result = try_invoke("clear_manual_lock", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn set_log_favorite(filename: &str, favorite: bool) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "favorite", &JsValue::from_bool(favorite));
    let result = try_invoke("set_log_favorite", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn set_log_meta(filename: &str, tags: &[String], note: &str) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(
        &obj,
        "tags",
        &serde_wasm_bindgen::to_value(tags).map_err(|e| e.to_string())?,
    );
    js_set(&obj, "note", &JsValue::from_str(note));
    let result = try_invoke("set_log_meta", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn set_pull_hidden(filename: &str, start_ms: i64, hidden: bool) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "startMs", &JsValue::from_f64(start_ms as f64));
    js_set(&obj, "hidden", &JsValue::from_bool(hidden));
    let result = try_invoke("set_pull_hidden", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn remove_run_tag_for_log(filename: &str, tag: &str) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "tag", &JsValue::from_str(tag));
    let result = try_invoke("remove_run_tag_for_log", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn get_retained_content() -> Option<Vec<baras_types::history::ContentTag>> {
    from_js(invoke("get_retained_content", JsValue::NULL).await)
}

pub async fn set_retained_content(retain: &[baras_types::history::ContentTag]) -> Result<bool, String> {
    let result = try_invoke("set_retained_content", build_args("retain", retain)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn preview_log_cleanup() -> Option<baras_types::history::CleanupPlan> {
    from_js(invoke("preview_log_cleanup", JsValue::NULL).await)
}

pub async fn run_log_cleanup() -> Result<baras_types::history::CleanupReport, String> {
    let result = try_invoke("run_log_cleanup", JsValue::NULL).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn restore_log(filename: &str) -> Result<String, String> {
    let result = try_invoke("restore_log", build_args("filename", filename)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

/// Refused for the live log
pub async fn delete_logs(paths: &[String]) -> Result<baras_types::history::DeleteReport, String> {
    let result = try_invoke("delete_logs", build_args("paths", paths)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

/// Progress arrives on the `log-cleanup` event
pub async fn archive_logs(paths: &[String]) -> Result<baras_types::history::CleanupReport, String> {
    let result = try_invoke("archive_logs", build_args("paths", paths)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn set_log_parsely_link(path: &str, link: &str, visibility: u8) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "path", &JsValue::from_str(path));
    js_set(&obj, "link", &JsValue::from_str(link));
    js_set(&obj, "visibility", &JsValue::from_f64(visibility as f64));
    let result = try_invoke("set_log_parsely_link", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn get_operation_runs(filter: &baras_types::history::PullFilter) -> Option<baras_types::history::RunList> {
    from_js(invoke("get_operation_runs", build_args("filter", filter)).await)
}

pub async fn get_session_run_links() -> Vec<baras_types::history::RunLink> {
    from_js(invoke("get_session_run_links", JsValue::NULL).await).unwrap_or_default()
}

pub async fn get_operation_run(filename: &str, start_ms: i64) -> Option<baras_types::history::RunDetail> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "startMs", &JsValue::from_f64(start_ms as f64));
    from_js(invoke("get_operation_run", obj.into()).await).flatten()
}

pub async fn set_run_meta(filename: &str, start_ms: i64, meta: &baras_types::history::RunMeta) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "startMs", &JsValue::from_f64(start_ms as f64));
    js_set(
        &obj,
        "meta",
        &serde_wasm_bindgen::to_value(meta).unwrap_or(JsValue::NULL),
    );
    let result = try_invoke("set_run_meta", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn get_dummy_parses() -> Option<Vec<baras_types::history::DummyRow>> {
    from_js(invoke("get_dummy_parses", JsValue::NULL).await)
}

pub async fn get_pvp_matches() -> Option<Vec<baras_types::history::PvpMatchRow>> {
    from_js(invoke("get_pvp_matches", JsValue::NULL).await)
}

pub async fn get_boss_pulls(
    operation: &str,
    boss: &str,
    filter: &baras_types::history::PullFilter,
) -> Option<Vec<baras_types::history::PullRow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "operation", &JsValue::from_str(operation));
    js_set(&obj, "boss", &JsValue::from_str(boss));
    js_set(
        &obj,
        "filter",
        &serde_wasm_bindgen::to_value(filter).unwrap_or(JsValue::NULL),
    );
    from_js(invoke("get_boss_pulls", obj.into()).await)
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter Item Commands
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::{BossWithPath, EncounterItem};

pub async fn fetch_area_bosses(file_path: &str) -> Option<Vec<BossWithPath>> {
    let args = build_args("filePath", file_path);
    let result = invoke("fetch_area_bosses", args).await;
    from_js(result)
}

pub async fn create_encounter_item(
    boss_id: &str,
    file_path: &str,
    item: &EncounterItem,
) -> Result<EncounterItem, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    let item_js = serde_wasm_bindgen::to_value(item).unwrap_or(JsValue::NULL);
    js_set(&obj, "item", &item_js);

    let result = try_invoke("create_encounter_item", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to deserialize created item".to_string())
}

pub async fn update_encounter_item(
    boss_id: &str,
    file_path: &str,
    item: &EncounterItem,
    original_id: Option<&str>,
) -> Result<EncounterItem, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    let item_js = serde_wasm_bindgen::to_value(item).unwrap_or(JsValue::NULL);
    js_set(&obj, "item", &item_js);
    js_set(&obj, "originalId", &to_js(&original_id));

    let result = try_invoke("update_encounter_item", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to deserialize updated item".to_string())
}

pub async fn set_all_timer_roles(boss_id: &str, file_path: &str, roles: &[String]) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    let roles_js = serde_wasm_bindgen::to_value(roles).unwrap_or(JsValue::NULL);
    js_set(&obj, "roles", &roles_js);
    try_invoke("set_all_timer_roles", obj.into()).await.map(|_| ())
}

/// No boss = every boss of the area. Returns how many timers changed
pub async fn set_timer_sounds(file_path: &str, boss_id: Option<&str>, on: bool) -> Result<usize, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(&obj, "bossId", &boss_id.map_or(JsValue::NULL, JsValue::from_str));
    js_set(&obj, "on", &JsValue::from_bool(on));
    let result = try_invoke("set_timer_sounds", obj.into()).await?;
    Ok(from_js(result).unwrap_or_default())
}

pub async fn take_timer_prefs_notice() -> Option<crate::types::TimerPrefsNotice> {
    from_js(invoke("take_timer_prefs_notice", JsValue::NULL).await)
}

pub async fn reset_timer_preference_fields(
    boss_id: &str,
    file_path: &str,
    timer_id: &str,
    fields: &[&str],
) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(&obj, "timerId", &JsValue::from_str(timer_id));
    js_set(
        &obj,
        "fields",
        &serde_wasm_bindgen::to_value(fields).unwrap_or(JsValue::NULL),
    );
    try_invoke("reset_timer_preference_fields", obj.into()).await?;
    Ok(())
}

pub async fn delete_encounter_item(
    item_type: &str,
    item_id: &str,
    boss_id: &str,
    file_path: &str,
) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "itemType", &JsValue::from_str(item_type));
    js_set(&obj, "itemId", &JsValue::from_str(item_id));
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));

    try_invoke("delete_encounter_item", obj.into()).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter Editor Commands
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::AreaListItem;

pub async fn get_area_index() -> Option<Vec<AreaListItem>> {
    let result = invoke("get_area_index", JsValue::NULL).await;
    from_js(result)
}

pub async fn get_timer_overlay_counts() -> Option<baras_types::TimerOverlayCounts> {
    from_js(invoke("get_timer_overlay_counts", JsValue::NULL).await)
}

use crate::types::{BossEditItem, NewAreaRequest};

pub async fn create_boss(boss: &BossEditItem) -> Result<BossEditItem, String> {
    let args = build_args("boss", boss);
    let result = try_invoke("create_boss", args).await?;
    from_js(result).ok_or_else(|| "Failed to parse boss response".to_string())
}

pub async fn create_area(area: &NewAreaRequest) -> Result<String, String> {
    let args = build_args("area", area);
    let result = try_invoke("create_area", args).await?;
    from_js(result).ok_or_else(|| "Failed to parse area response".to_string())
}

pub async fn delete_boss(boss_id: &str, file_path: &str) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    try_invoke("delete_boss", obj.into()).await.map(|_| ())
}

pub async fn delete_area(file_path: &str) -> Result<(), String> {
    try_invoke("delete_area", build_args("filePath", file_path))
        .await
        .map(|_| ())
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter Export/Import
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::{ExportResult, ImportPreview};

pub async fn export_encounter_toml(boss_id: Option<&str>, file_path: &str) -> Result<ExportResult, String> {
    let obj = js_sys::Object::new();
    match boss_id {
        Some(id) => js_set(&obj, "bossId", &JsValue::from_str(id)),
        None => js_set(&obj, "bossId", &JsValue::NULL),
    }
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    let result = try_invoke("export_encounter_toml", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse export result".to_string())
}

/// `Ok(false)` when the dialog was cancelled
pub async fn save_export_file(default_name: &str, content: &str) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "defaultName", &JsValue::from_str(default_name));
    js_set(&obj, "content", &JsValue::from_str(content));
    Ok(try_invoke("save_export_file", obj.into())
        .await?
        .as_bool()
        .unwrap_or(false))
}

pub async fn copy_text(text: &str) -> Result<(), String> {
    try_invoke("copy_text", build_args("text", &text)).await?;
    Ok(())
}

pub async fn read_clipboard_text() -> Result<String, String> {
    let result = try_invoke("read_clipboard_text", JsValue::NULL).await?;
    result
        .as_string()
        .ok_or_else(|| "The clipboard holds no text".to_string())
}

pub async fn copy_encounter_item(item: &EncounterItem) -> Result<(), String> {
    try_invoke("copy_encounter_item", build_args("item", item)).await?;
    Ok(())
}

pub async fn paste_encounter_item(
    boss_id: &str,
    file_path: &str,
    item_type: &str,
    toml_content: &str,
) -> Result<EncounterItem, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(&obj, "itemType", &JsValue::from_str(item_type));
    js_set(&obj, "tomlContent", &JsValue::from_str(toml_content));
    let result = try_invoke("paste_encounter_item", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse pasted item".to_string())
}

pub async fn preview_import_encounter(
    toml_content: &str,
    target_file_path: Option<&str>,
) -> Result<ImportPreview, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "tomlContent", &JsValue::from_str(toml_content));
    match target_file_path {
        Some(p) => js_set(&obj, "targetFilePath", &JsValue::from_str(p)),
        None => js_set(&obj, "targetFilePath", &JsValue::NULL),
    }
    let result = try_invoke("preview_import_encounter", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse import preview".to_string())
}

pub async fn import_encounter_toml(toml_content: &str, target_file_path: Option<&str>) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "tomlContent", &JsValue::from_str(toml_content));
    match target_file_path {
        Some(p) => js_set(&obj, "targetFilePath", &JsValue::from_str(p)),
        None => js_set(&obj, "targetFilePath", &JsValue::NULL),
    }
    try_invoke("import_encounter_toml", obj.into()).await?;
    Ok(())
}

/// `Ok(None)` when the dialog was cancelled
pub async fn read_import_file() -> Result<Option<String>, String> {
    Ok(try_invoke("read_import_file", JsValue::NULL).await?.as_string())
}

pub async fn update_boss_notes(boss_id: &str, file_path: &str, notes: Option<String>) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    match notes {
        Some(ref n) => js_set(&obj, "notes", &JsValue::from_str(n)),
        None => js_set(&obj, "notes", &JsValue::NULL),
    }
    try_invoke("update_boss_notes", obj.into()).await?;
    Ok(())
}

pub async fn update_boss_maps(
    boss_id: &str,
    file_path: &str,
    maps: &[baras_types::MapDefinition],
) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(
        &obj,
        "maps",
        &serde_wasm_bindgen::to_value(maps).unwrap_or(JsValue::NULL),
    );
    try_invoke("update_boss_maps", obj.into()).await?;
    Ok(())
}

pub async fn update_boss_enabled(boss_id: &str, file_path: &str, enabled: bool) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(&obj, "enabled", &JsValue::from_bool(enabled));
    try_invoke("update_boss_enabled", obj.into()).await?;
    Ok(())
}

pub async fn update_boss_is_final_boss(boss_id: &str, file_path: &str, is_final_boss: bool) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "bossId", &JsValue::from_str(boss_id));
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(&obj, "isFinalBoss", &JsValue::from_bool(is_final_boss));
    try_invoke("update_boss_is_final_boss", obj.into()).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Editor Commands
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::EffectListItem;

pub async fn get_effect_definitions() -> Option<Vec<EffectListItem>> {
    let result = invoke("get_effect_definitions", JsValue::NULL).await;
    from_js(result)
}

pub async fn update_effect_definition(effect: &EffectListItem) -> Result<(), String> {
    let args = build_args("effect", effect);
    try_invoke("update_effect_definition", args).await?;
    Ok(())
}

pub async fn delete_effect_definition(effect_id: &str) -> Result<(), String> {
    let args = build_args("effectId", effect_id);
    try_invoke("delete_effect_definition", args).await?;
    Ok(())
}

pub async fn create_effect_definition(effect: &EffectListItem) -> Result<EffectListItem, String> {
    let args = build_args("effect", effect);
    let result = try_invoke("create_effect_definition", args).await?;
    from_js(result).ok_or_else(|| "Failed to deserialize created effect".to_string())
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Export/Import
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::EffectImportPreview;

/// `None` exports all
pub async fn export_effects_toml(effect_ids: Option<&[String]>) -> Result<String, String> {
    let result = try_invoke("export_effects_toml", build_args("effectIds", &effect_ids)).await?;
    result
        .as_string()
        .ok_or_else(|| "Failed to get export content".to_string())
}

pub async fn set_effect_toggles(
    effect_ids: &[String],
    enabled: Option<bool>,
    audio: Option<bool>,
) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "effectIds", &to_js(effect_ids));
    js_set(&obj, "enabled", &to_js(&enabled));
    js_set(&obj, "audio", &to_js(&audio));
    try_invoke("set_effect_toggles", obj.into()).await?;
    Ok(())
}

pub async fn preview_import_effects(toml_content: &str) -> Result<EffectImportPreview, String> {
    let result = try_invoke("preview_import_effects", build_args("tomlContent", &toml_content)).await?;
    from_js(result).ok_or_else(|| "Failed to parse import preview".to_string())
}

pub async fn import_effects_toml(toml_content: &str) -> Result<(), String> {
    try_invoke("import_effects_toml", build_args("tomlContent", &toml_content)).await?;
    Ok(())
}

pub async fn get_icon_preview(ability_id: u64) -> Option<String> {
    match try_invoke("get_icon_preview", build_args("abilityId", &ability_id)).await {
        Ok(result) => from_js(result),
        Err(_) => None,
    }
}

/// Icon by its game file name (talents have no ability id in the icon map)
pub async fn get_icon_by_name(name: &str) -> Option<String> {
    match try_invoke("get_icon_by_name", build_args("name", &name)).await {
        Ok(result) => from_js(result),
        Err(_) => None,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Catalogue
// ─────────────────────────────────────────────────────────────────────────────

/// One discipline's talent tree and effect menu
pub async fn get_catalogue_view(discipline: &str) -> Result<CatalogueView, String> {
    let result = try_invoke("get_catalogue_view", build_args("discipline", &discipline)).await?;
    from_js(result).ok_or_else(|| "Unreadable catalogue".to_string())
}

pub async fn refresh_effect_catalogue() -> Result<CatalogueRefresh, String> {
    let result = try_invoke("refresh_effect_catalogue", JsValue::NULL).await?;
    from_js(result).ok_or_else(|| "Unreadable catalogue refresh result".to_string())
}

/// Pick a talent by hand; `None` lets the logs or the default decide again
pub async fn set_talent_pick(discipline: &str, level: u8, talent: Option<&str>) -> Result<(), String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "discipline", &to_js(&discipline));
    js_set(&obj, "level", &to_js(&level));
    js_set(&obj, "talent", &to_js(&talent));
    try_invoke("set_talent_pick", obj.into()).await?;
    Ok(())
}

/// `latest_only`: just the newest log, for the last fight
pub async fn scan_talent_logs(latest_only: bool) -> Result<TalentScanSummary, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "latestOnly", &to_js(&latest_only));
    let result = try_invoke("scan_talent_logs", obj.into()).await?;
    from_js(result).ok_or_else(|| "Unreadable scan result".to_string())
}

/// One effect as it stands
pub async fn get_effect_definition(effect_id: &str) -> Result<EffectListItem, String> {
    let result = try_invoke("get_effect_definition", build_args("effectId", &effect_id)).await?;
    from_js(result).ok_or_else(|| "Unreadable effect".to_string())
}

/// Names of the effects the entry replaced
pub async fn resolve_catalogue_overlap(effect_id: &str, choice: OverlapChoice) -> Result<Vec<String>, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "effectId", &to_js(&effect_id));
    js_set(&obj, "choice", &to_js(&choice));
    let result = try_invoke("resolve_catalogue_overlap", obj.into()).await?;
    Ok(from_js(result).unwrap_or_default())
}

/// Switch effects over to their catalogue entries; returns the names of those switched off
pub async fn move_effects(ids: &[String]) -> Result<Vec<String>, String> {
    let result = try_invoke("move_effects", build_args("ids", &ids)).await?;
    Ok(from_js(result).unwrap_or_default())
}

pub async fn undo_effect_moves(ids: &[String]) -> Result<(), String> {
    try_invoke("undo_effect_moves", build_args("ids", &ids)).await?;
    Ok(())
}

/// Stop offering a move for these effects
pub async fn keep_effects(ids: &[String]) -> Result<(), String> {
    try_invoke("keep_effects", build_args("ids", &ids)).await?;
    Ok(())
}

pub async fn get_mirror_abilities() -> Vec<MirrorAbility> {
    from_js(invoke("get_mirror_abilities", JsValue::NULL).await).unwrap_or_default()
}

// ─────────────────────────────────────────────────────────────────────────────
// Parsely Upload
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ParselyUploadResponse {
    pub success: bool,
    pub link: Option<String>,
    pub error: Option<String>,
}

pub async fn upload_to_parsely(
    path: &str,
    visibility: u8,
    notes: Option<String>,
    guild_log: bool,
    guild: Option<String>,
    no_guild: bool,
) -> Result<ParselyUploadResponse, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "path", &JsValue::from_str(path));
    js_set(&obj, "visibility", &JsValue::from_f64(visibility as f64));
    js_set(&obj, "notes", &to_js(&notes));
    js_set(&obj, "guildLog", &JsValue::from_bool(guild_log));
    js_set(&obj, "guild", &to_js(&guild));
    js_set(&obj, "noGuild", &JsValue::from_bool(no_guild));
    let result = try_invoke("upload_to_parsely", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse upload response".to_string())
}

pub async fn upload_encounter_to_parsely(
    path: &str,
    start_line: u64,
    end_line: u64,
    area_entered_line: Option<u64>,
    visibility: u8,
    notes: Option<String>,
    guild_log: bool,
    guild: Option<String>,
    no_guild: bool,
) -> Result<ParselyUploadResponse, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "path", &JsValue::from_str(path));
    js_set(&obj, "startLine", &JsValue::from_f64(start_line as f64));
    js_set(&obj, "endLine", &JsValue::from_f64(end_line as f64));
    js_set(&obj, "areaEnteredLine", &to_js(&area_entered_line));
    js_set(&obj, "visibility", &JsValue::from_f64(visibility as f64));
    js_set(&obj, "notes", &to_js(&notes));
    js_set(&obj, "guildLog", &JsValue::from_bool(guild_log));
    js_set(&obj, "guild", &to_js(&guild));
    js_set(&obj, "noGuild", &JsValue::from_bool(no_guild));
    let result = try_invoke("upload_encounter_to_parsely", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse upload response".to_string())
}

pub async fn set_encounter_parsely_link(encounter_id: u64, link: &str, visibility: u8) -> Result<bool, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterId", &JsValue::from_f64(encounter_id as f64));
    js_set(&obj, "link", &JsValue::from_str(link));
    js_set(&obj, "visibility", &JsValue::from_f64(visibility as f64));
    let result = try_invoke("set_encounter_parsely_link", obj.into()).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

// ─────────────────────────────────────────────────────────────────────────────
// Audio File Picker
// ─────────────────────────────────────────────────────────────────────────────

pub async fn list_sound_files() -> Vec<crate::types::SoundCategory> {
    let result = invoke("list_sound_files", JsValue::NULL).await;
    from_js(result).unwrap_or_default()
}

pub async fn pick_audio_file() -> Option<String> {
    let result = invoke("pick_audio_file", JsValue::NULL).await;
    from_js(result).unwrap_or(None)
}

pub async fn preview_sound(filename: &str) -> Result<(), String> {
    try_invoke("preview_sound", build_args("filename", filename))
        .await
        .map(|_| ())
}

pub async fn preview_overlay_entry(
    request: &baras_types::preview::OverlayPreviewRequest,
) -> Result<Vec<String>, String> {
    let result = try_invoke("preview_overlay_entry", build_args("request", request)).await?;
    Ok(from_js(result).unwrap_or_default())
}

pub async fn preview_tts() -> Result<(), String> {
    try_invoke("preview_tts", JsValue::NULL).await.map(|_| ())
}

pub async fn list_tts_voices() -> Vec<baras_types::VoiceOption> {
    from_js(invoke("list_tts_voices", JsValue::NULL).await).unwrap_or_default()
}

/// Picked on the Rust side to keep macOS security-scoped access
pub async fn pick_log_directory() -> Option<String> {
    let result = invoke("pick_log_directory", JsValue::NULL).await;
    from_js(result).unwrap_or(None)
}

pub async fn pick_archive_directory() -> Option<String> {
    let result = invoke("pick_archive_directory", JsValue::NULL).await;
    from_js(result).unwrap_or(None)
}

pub async fn get_archive_directory() -> Option<String> {
    from_js(invoke("get_archive_directory", JsValue::NULL).await)
}

/// None = default folder; moves every archive there
pub async fn set_archive_directory(path: Option<&str>) -> Result<baras_types::history::ArchiveMoveReport, String> {
    let result = try_invoke("set_archive_directory", build_args("path", &path)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

pub async fn retry_archive_move(from: &str) -> Result<baras_types::history::ArchiveMoveReport, String> {
    let result = try_invoke("retry_archive_move", build_args("from", from)).await?;
    from_js(result).ok_or_else(|| "Failed to parse response".to_string())
}

/// Always false off Windows
pub async fn is_onedrive_path(path: &str) -> bool {
    from_js(invoke("is_onedrive_path", build_args("path", path)).await).unwrap_or(false)
}

// ─────────────────────────────────────────────────────────────────────────────
// Game Environments
// ─────────────────────────────────────────────────────────────────────────────

pub async fn get_game_environments() -> baras_types::GameEnvironments {
    from_js(invoke("get_game_environments", JsValue::NULL).await).unwrap_or_default()
}

pub async fn add_game_environment(name: &str) -> Result<(), String> {
    try_invoke("add_game_environment", build_args("name", name)).await?;
    Ok(())
}

pub async fn open_config_folder() -> Result<(), String> {
    try_invoke("open_config_folder", JsValue::NULL).await?;
    Ok(())
}

pub async fn delete_game_environment(name: &str) -> Result<(), String> {
    try_invoke("delete_game_environment", build_args("name", name)).await?;
    Ok(())
}

/// None = Live; false when the app could not restart itself (dev builds)
pub async fn switch_game_environment(name: Option<&str>) -> Result<bool, String> {
    let result = try_invoke("switch_game_environment", build_args("name", &name)).await?;
    Ok(from_js(result).unwrap_or(false))
}

// ─────────────────────────────────────────────────────────────────────────────
// Updater Commands
// ─────────────────────────────────────────────────────────────────────────────

pub async fn install_update() -> Result<(), String> {
    try_invoke("install_update", JsValue::NULL).await?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Query Commands (Data Explorer)
// ─────────────────────────────────────────────────────────────────────────────

pub use baras_types::{
    AbilityBreakdown, AbilityUsageRow, BreakdownMode, CombatLogFilters, CombatLogFindMatch, CombatLogRow,
    CombatLogSortColumn, DamageTakenSummary, DataTab, DeathRecap, DeathRecapEventKind, DefensiveReport,
    EffectChartData, EffectUptimeCell, EffectWindow, EncounterRatings, EncounterTimeline, EntityBreakdown,
    EntityTimeSeries, GroupMetric, GroupTimeSeries, GroupedEntityNames, HpPoint, NpcHealthRow, NpcSpawn, PhaseSegment,
    PlayerDeath, PvpFaction, RaidDebuffCell, RaidDebuffReport, RaidOverviewRow, ReplayData, RotationAnalysis,
    SortDirection, ThreatReport, TimeRange, TimeSeriesPoint,
};

pub async fn query_breakdown(
    tab: DataTab,
    encounter_idx: Option<u32>,
    entity_name: Option<&str>,
    entity_id: Option<i64>,
    time_range: Option<&TimeRange>,
    entity_types: Option<&[&str]>,
    breakdown_mode: Option<&BreakdownMode>,
    duration_secs: Option<f32>,
) -> Option<Vec<AbilityBreakdown>> {
    let obj = js_sys::Object::new();
    let tab_js = serde_wasm_bindgen::to_value(&tab).unwrap_or(JsValue::NULL);
    js_set(&obj, "tab", &tab_js);
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "entityName", &to_js(&entity_name));
    js_set_entity_id(&obj, entity_id);
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "entityTypes", &to_js(&entity_types));
    js_set(&obj, "breakdownMode", &to_js(&breakdown_mode));
    js_set(&obj, "durationSecs", &to_js(&duration_secs));
    let result = invoke_query("query_breakdown", obj.into()).await;
    from_js(result)
}

pub async fn query_entity_breakdown(
    tab: DataTab,
    encounter_idx: Option<u32>,
    time_range: Option<&TimeRange>,
) -> Option<Vec<EntityBreakdown>> {
    let obj = js_sys::Object::new();
    let tab_js = serde_wasm_bindgen::to_value(&tab).unwrap_or(JsValue::NULL);
    js_set(&obj, "tab", &tab_js);
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "timeRange", &to_js(&time_range));
    let result = invoke_query("query_entity_breakdown", obj.into()).await;
    from_js(result)
}

pub async fn query_raid_overview(
    encounter_idx: Option<u32>,
    time_range: Option<&TimeRange>,
    duration_secs: Option<f32>,
) -> Option<Vec<RaidOverviewRow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "durationSecs", &to_js(&duration_secs));
    let result = invoke_query("query_raid_overview", obj.into()).await;
    from_js(result)
}

pub async fn query_parsely_ttk_ratings() -> std::collections::HashMap<u64, baras_types::TtkRating> {
    from_js::<Vec<(u64, baras_types::TtkRating)>>(invoke("query_parsely_ttk_ratings", JsValue::NULL).await)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SummaryKind {
    Group,
    Personal,
    /// `occurrence` picks one window
    Challenge {
        index: usize,
        occurrence: Option<usize>,
    },
    /// Of the player passed beside it
    Dummy,
}

/// `done` is false when the save dialog was cancelled
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CardCopied {
    pub done: bool,
    pub link: Option<String>,
}

fn card_copied(result: JsValue) -> Result<CardCopied, String> {
    from_js(result).ok_or_else(|| "Unexpected response".to_string())
}

/// `output`: "image" / "text" (clipboard) or "file" (save dialog)
pub async fn copy_run_summary(filename: &str, start_ms: i64, output: &str) -> Result<CardCopied, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &JsValue::from_str(filename));
    js_set(&obj, "startMs", &to_js(&start_ms));
    js_set(&obj, "output", &JsValue::from_str(output));
    card_copied(try_invoke("copy_run_summary", obj.into()).await?)
}

/// `output`: "image" / "text" (clipboard) or "file" (save dialog)
pub async fn copy_encounter_summary(
    encounter_idx: u32,
    card: SummaryKind,
    output: &str,
    percentiles: bool,
    player: Option<&str>,
) -> Result<CardCopied, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "player", &to_js(&player));
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "card", &to_js(&card));
    js_set(&obj, "output", &JsValue::from_str(output));
    js_set(&obj, "percentiles", &to_js(&percentiles));
    card_copied(try_invoke("copy_encounter_summary", obj.into()).await?)
}

pub async fn query_dummy_parse(
    encounter_idx: u32,
    source_name: &str,
    time_range: Option<&TimeRange>,
) -> Option<baras_types::DummyParse> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "sourceName", &JsValue::from_str(source_name));
    js_set(&obj, "timeRange", &to_js(&time_range));
    from_js(invoke("query_dummy_parse", obj.into()).await)
}

/// Empty unless a finished kill of a rated boss; `local_only`: None = table not downloaded yet
pub async fn query_parsely_percentiles(encounter_idx: u32, local_only: bool) -> Option<EncounterRatings> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "localOnly", &to_js(&local_only));
    // Not through the query cache: the backend holds the tables and decides when to retry
    from_js(invoke("query_parsely_percentiles", obj.into()).await)
}

pub async fn query_npc_health(encounter_idx: Option<u32>, time_range: Option<&TimeRange>) -> Option<Vec<NpcHealthRow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "timeRange", &to_js(&time_range));
    let result = invoke_query("query_npc_health", obj.into()).await;
    from_js(result)
}

pub async fn query_entity_time_series(
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    entity: Option<&str>,
    time_range: Option<&TimeRange>,
) -> Option<EntityTimeSeries> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "bucketMs", &JsValue::from_f64(bucket_ms as f64));
    js_set(&obj, "entity", &to_js(&entity));
    js_set(&obj, "timeRange", &to_js(&time_range));
    let result = invoke_query("query_entity_time_series", obj.into()).await;
    from_js(result)
}

/// `source` is a name or `id:<instance>`
pub async fn query_effect_uptime_by_target(
    encounter_idx: Option<u32>,
    source: &str,
    time_range: Option<&TimeRange>,
    duration_secs: f32,
) -> Option<Vec<EffectUptimeCell>> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "encounterIdx",
        &encounter_idx.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)),
    );
    js_set(&obj, "source", &JsValue::from_str(source));
    let tr = time_range.and_then(|tr| serde_wasm_bindgen::to_value(tr).ok());
    js_set(&obj, "timeRange", &tr.unwrap_or(JsValue::NULL));
    js_set(&obj, "durationSecs", &JsValue::from_f64(duration_secs as f64));
    from_js(invoke_query("query_effect_uptime_by_target", obj.into()).await)
}

pub async fn query_replay(encounter_idx: Option<u32>) -> Option<ReplayData> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "encounterIdx",
        &encounter_idx.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)),
    );
    from_js(invoke_query("query_replay", obj.into()).await)
}

pub async fn query_replay_timers(encounter_idx: u32) -> baras_types::ReplayTimers {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &JsValue::from_f64(encounter_idx as f64));
    from_js(invoke("query_replay_timers", obj.into()).await).unwrap_or_default()
}

/// Downloaded when needed; `allow` records the user's agreement to downloads
pub async fn get_replay_maps(encounter_idx: u32, allow: bool) -> baras_types::ReplayMaps {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &JsValue::from_f64(encounter_idx as f64));
    js_set(&obj, "allow", &JsValue::from_bool(allow));
    from_js(invoke("get_replay_maps", obj.into()).await).unwrap_or(baras_types::ReplayMaps {
        maps: Vec::new(),
        status: baras_types::ReplayMapStatus::Unavailable,
    })
}

/// For a pull not in the open log; never downloads
pub async fn get_boss_maps(area_id: i64, area: &str, boss: &str) -> baras_types::ReplayMaps {
    let obj = js_sys::Object::new();
    js_set(&obj, "areaId", &JsValue::from_f64(area_id as f64));
    js_set(&obj, "areaName", &JsValue::from_str(area));
    js_set(&obj, "boss", &JsValue::from_str(boss));
    js_set(&obj, "allow", &JsValue::from_bool(false));
    from_js(invoke("get_replay_maps", obj.into()).await).unwrap_or(baras_types::ReplayMaps {
        maps: Vec::new(),
        status: baras_types::ReplayMapStatus::Unavailable,
    })
}

pub async fn get_replay_map_storage() -> u64 {
    from_js(invoke("get_replay_map_storage", JsValue::NULL).await).unwrap_or(0)
}

pub async fn clear_replay_maps() {
    let _ = try_invoke("clear_replay_maps", JsValue::NULL).await;
}

pub async fn get_boss_map_pages(
    file_path: &str,
    maps: &[baras_types::MapDefinition],
    pages: &[String],
) -> baras_types::BossMapPages {
    let obj = js_sys::Object::new();
    js_set(&obj, "filePath", &JsValue::from_str(file_path));
    js_set(
        &obj,
        "maps",
        &serde_wasm_bindgen::to_value(maps).unwrap_or(JsValue::NULL),
    );
    js_set(
        &obj,
        "pages",
        &serde_wasm_bindgen::to_value(pages).unwrap_or(JsValue::NULL),
    );
    from_js(invoke("get_boss_map_pages", obj.into()).await).unwrap_or_default()
}

pub async fn get_replay_map_image(image: &str) -> Option<String> {
    from_js(invoke("get_replay_map_image", build_args("image", image)).await)
}

pub async fn query_raid_debuffs(
    encounter_idx: Option<u32>,
    time_range: Option<&TimeRange>,
) -> Option<RaidDebuffReport> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "encounterIdx",
        &encounter_idx.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)),
    );
    let tr = time_range.and_then(|tr| serde_wasm_bindgen::to_value(tr).ok());
    js_set(&obj, "timeRange", &tr.unwrap_or(JsValue::NULL));
    from_js(invoke_query("query_raid_debuffs", obj.into()).await)
}

/// `ThreatReport::clipped` narrows it to a range
pub async fn query_threat_report(encounter_idx: Option<u32>) -> Option<ThreatReport> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "encounterIdx",
        &encounter_idx.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)),
    );
    from_js(invoke_query("query_threat_report", obj.into()).await)
}

pub async fn query_group_over_time(
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    metric: GroupMetric,
    time_range: Option<&TimeRange>,
) -> Option<GroupTimeSeries> {
    let obj = js_sys::Object::new();
    js_set(
        &obj,
        "encounterIdx",
        &encounter_idx.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64)),
    );
    js_set(&obj, "bucketMs", &JsValue::from_f64(bucket_ms as f64));
    js_set(
        &obj,
        "metric",
        &serde_wasm_bindgen::to_value(&metric).unwrap_or(JsValue::NULL),
    );
    let tr = time_range.and_then(|tr| serde_wasm_bindgen::to_value(tr).ok());
    js_set(&obj, "timeRange", &tr.unwrap_or(JsValue::NULL));
    from_js(invoke_query("query_group_over_time", obj.into()).await)
}

pub async fn query_encounter_timeline(encounter_idx: Option<u32>) -> Option<EncounterTimeline> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    let result = invoke_query("query_encounter_timeline", obj.into()).await;
    from_js(result)
}

/// An encounter of the open log, or a History row by file name and start
pub async fn compare_candidates(
    filename: Option<&str>,
    start_ms: Option<i64>,
    encounter_idx: Option<u32>,
) -> Result<baras_types::CompareCandidates, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "filename", &to_js(&filename));
    js_set(&obj, "startMs", &to_js(&start_ms));
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    let value = try_invoke("compare_candidates", obj.into()).await?;
    from_js(value).ok_or_else(|| "Failed to read the pull list".to_string())
}

pub async fn compare_replay(
    a: &baras_types::CompareSide,
    b: &baras_types::CompareSide,
) -> Result<baras_types::CompareReplay, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "a", &to_js(a));
    js_set(&obj, "b", &to_js(b));
    let value = try_invoke("compare_replay", obj.into()).await?;
    from_js(value).ok_or_else(|| "Failed to read the replay".to_string())
}

pub async fn compare_players(
    a: &baras_types::CompareSide,
    b: &baras_types::CompareSide,
    cut: &baras_types::CompareCut,
    player_a: &str,
    player_b: &str,
) -> Result<baras_types::ComparePlayers, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "a", &to_js(a));
    js_set(&obj, "b", &to_js(b));
    js_set(&obj, "cut", &to_js(cut));
    js_set(&obj, "playerA", &to_js(&player_a));
    js_set(&obj, "playerB", &to_js(&player_b));
    let value = try_invoke("compare_players", obj.into()).await?;
    from_js(value).ok_or_else(|| "Failed to read the comparison".to_string())
}

pub async fn compare_pulls(
    a: &baras_types::CompareSide,
    b: &baras_types::CompareSide,
    cut: &baras_types::CompareCut,
) -> Result<baras_types::CompareData, String> {
    let obj = js_sys::Object::new();
    js_set(&obj, "a", &to_js(a));
    js_set(&obj, "b", &to_js(b));
    js_set(&obj, "cut", &to_js(cut));
    let value = try_invoke("compare_pulls", obj.into()).await?;
    from_js(value).ok_or_else(|| "Failed to read the comparison".to_string())
}

pub async fn query_effect_uptime(
    encounter_idx: Option<u32>,
    target_name: Option<&str>,
    time_range: Option<&TimeRange>,
    duration_secs: f32,
    source_filter: Option<&str>,
) -> Option<Vec<EffectChartData>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "targetName", &to_js(&target_name));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "durationSecs", &JsValue::from_f64(duration_secs as f64));
    js_set(&obj, "sourceFilter", &to_js(&source_filter));
    let result = invoke_query("query_effect_uptime", obj.into()).await;
    from_js(result)
}

pub async fn query_effect_windows(
    encounter_idx: Option<u32>,
    effect_id: i64,
    target_name: Option<&str>,
    time_range: Option<&TimeRange>,
    duration_secs: f32,
    source_filter: Option<&str>,
) -> Option<Vec<EffectWindow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "effectId", &JsValue::from_f64(effect_id as f64));
    js_set(&obj, "targetName", &to_js(&target_name));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "durationSecs", &JsValue::from_f64(duration_secs as f64));
    js_set(&obj, "sourceFilter", &to_js(&source_filter));
    let result = invoke_query("query_effect_windows", obj.into()).await;
    from_js(result)
}

pub async fn query_combat_log(
    encounter_idx: Option<u32>,
    offset: u64,
    limit: u64,
    source_filter: Option<&str>,
    target_filter: Option<&str>,
    search_filter: Option<&str>,
    time_range: Option<&TimeRange>,
    event_filters: Option<&CombatLogFilters>,
    sort_column: CombatLogSortColumn,
    sort_direction: SortDirection,
) -> Option<Vec<CombatLogRow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "offset", &JsValue::from_f64(offset as f64));
    js_set(&obj, "limit", &JsValue::from_f64(limit as f64));
    js_set(&obj, "sourceFilter", &to_js(&source_filter));
    js_set(&obj, "targetFilter", &to_js(&target_filter));
    js_set(&obj, "searchFilter", &to_js(&search_filter));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "eventFilters", &to_js(&event_filters));
    let sc_js = serde_wasm_bindgen::to_value(&sort_column).unwrap_or(JsValue::NULL);
    js_set(&obj, "sortColumn", &sc_js);
    let sd_js = serde_wasm_bindgen::to_value(&sort_direction).unwrap_or(JsValue::NULL);
    js_set(&obj, "sortDirection", &sd_js);
    let result = invoke("query_combat_log", obj.into()).await;
    from_js(result)
}

pub async fn query_combat_log_count(
    encounter_idx: Option<u32>,
    source_filter: Option<&str>,
    target_filter: Option<&str>,
    search_filter: Option<&str>,
    time_range: Option<&TimeRange>,
    event_filters: Option<&CombatLogFilters>,
) -> Option<u64> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "sourceFilter", &to_js(&source_filter));
    js_set(&obj, "targetFilter", &to_js(&target_filter));
    js_set(&obj, "searchFilter", &to_js(&search_filter));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "eventFilters", &to_js(&event_filters));
    let result = invoke("query_combat_log_count", obj.into()).await;
    from_js(result)
}

pub async fn query_combat_log_find(
    encounter_idx: Option<u32>,
    find_text: &str,
    source_filter: Option<&str>,
    target_filter: Option<&str>,
    search_filter: Option<&str>,
    time_range: Option<&TimeRange>,
    event_filters: Option<&CombatLogFilters>,
    sort_column: CombatLogSortColumn,
    sort_direction: SortDirection,
) -> Option<Vec<CombatLogFindMatch>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "findText", &JsValue::from_str(find_text));
    js_set(&obj, "sourceFilter", &to_js(&source_filter));
    js_set(&obj, "targetFilter", &to_js(&target_filter));
    js_set(&obj, "searchFilter", &to_js(&search_filter));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "eventFilters", &to_js(&event_filters));
    let sc_js = serde_wasm_bindgen::to_value(&sort_column).unwrap_or(JsValue::NULL);
    js_set(&obj, "sortColumn", &sc_js);
    let sd_js = serde_wasm_bindgen::to_value(&sort_direction).unwrap_or(JsValue::NULL);
    js_set(&obj, "sortDirection", &sd_js);
    let result = invoke("query_combat_log_find", obj.into()).await;
    from_js(result)
}

pub async fn query_source_names(encounter_idx: Option<u32>) -> Option<GroupedEntityNames> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    let result = invoke_query("query_source_names", obj.into()).await;
    from_js(result)
}

pub async fn query_target_names(encounter_idx: Option<u32>) -> Option<GroupedEntityNames> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    let result = invoke_query("query_target_names", obj.into()).await;
    from_js(result)
}

pub async fn query_player_deaths(encounter_idx: Option<u32>) -> Option<Vec<PlayerDeath>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    let result = invoke_query("query_player_deaths", obj.into()).await;
    from_js(result)
}

pub async fn query_death_recap(
    encounter_idx: Option<u32>,
    player_name: &str,
    death_time_secs: f32,
) -> Option<DeathRecap> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "playerName", &JsValue::from_str(player_name));
    js_set(&obj, "deathTimeSecs", &JsValue::from_f64(death_time_secs as f64));
    let result = invoke_query("query_death_recap", obj.into()).await;
    from_js(result)
}

/// No `entity_name`: every target of `target_types` (the group total).
pub async fn query_damage_taken_summary(
    encounter_idx: Option<u32>,
    entity_name: Option<&str>,
    entity_id: Option<i64>,
    target_types: Option<&[&str]>,
    time_range: Option<&TimeRange>,
    entity_types: Option<&[&str]>,
) -> Option<DamageTakenSummary> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "entityName", &to_js(&entity_name));
    js_set_entity_id(&obj, entity_id);
    js_set(&obj, "targetTypes", &to_js(&target_types));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "entityTypes", &to_js(&entity_types));
    let result = invoke_query("query_damage_taken_summary", obj.into()).await;
    from_js(result)
}

pub async fn query_defensive_windows(
    encounter_idx: Option<u32>,
    player: &str,
    time_range: Option<&TimeRange>,
    duration_secs: f32,
) -> Option<DefensiveReport> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "player", &JsValue::from_str(player));
    js_set(&obj, "timeRange", &to_js(&time_range));
    js_set(&obj, "durationSecs", &JsValue::from_f64(duration_secs as f64));
    from_js(invoke_query("query_defensive_windows", obj.into()).await)
}

pub async fn query_rotation(
    encounter_idx: Option<u32>,
    source_name: &str,
    anchor_ability_id: i64,
    time_range: Option<&TimeRange>,
) -> Option<RotationAnalysis> {
    let obj = js_sys::Object::new();
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "sourceName", &JsValue::from_str(source_name));
    js_set(&obj, "anchorAbilityId", &JsValue::from_f64(anchor_ability_id as f64));
    js_set(&obj, "timeRange", &to_js(&time_range));
    let result = invoke_query("query_rotation", obj.into()).await;
    from_js(result)
}

pub async fn query_ability_usage(
    source_name: &str,
    encounter_idx: Option<u32>,
    time_range: Option<&TimeRange>,
) -> Option<Vec<AbilityUsageRow>> {
    let obj = js_sys::Object::new();
    js_set(&obj, "sourceName", &JsValue::from_str(source_name));
    js_set(&obj, "encounterIdx", &to_js(&encounter_idx));
    js_set(&obj, "timeRange", &to_js(&time_range));
    let result = invoke_query("query_ability_usage", obj.into()).await;
    from_js(result)
}

// ─────────────────────────────────────────────────────────────────────────────
// Changelog Commands
// ─────────────────────────────────────────────────────────────────────────────

use crate::types::ChangelogResponse;

/// Every version when `history`, otherwise the ones not yet viewed
pub async fn get_changelog(history: bool) -> Option<ChangelogResponse> {
    let result = invoke("get_changelog", build_args("history", &history)).await;
    from_js(result)
}

pub async fn mark_changelog_viewed() {
    invoke("mark_changelog_viewed", JsValue::NULL).await;
}
