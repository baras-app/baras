use baras_types::{OverlaySettings, OverlayStatus, Screen};
use std::sync::atomic::Ordering;
use tauri::State;

use crate::overlay::{MetricType, OverlayCommand, OverlayManager, OverlayType, SharedOverlayState};
use crate::service::ServiceHandle;
use baras_overlay::RaidGridLayout;

// ─────────────────────────────────────────────────────────────────────────────
// Response Types
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn enable_screen_capture() -> Result<(), String> {
    let token = crate::paths::screen_capture_token();
    baras_overlay::capture::enable_portal(token.as_deref())
        .await
        .map_err(|e| e.to_string())
}

// ─────────────────────────────────────────────────────────────────────────────
// Show/Hide Commands
// ─────────────────────────────────────────────────────────────────────────────

/// Only shows if overlays_visible is true
#[tauri::command]
pub async fn show_overlay(
    kind: OverlayType,
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::show(kind, &state, &service).await
}

#[tauri::command]
pub async fn hide_overlay(
    kind: OverlayType,
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::hide(kind, &state, &service).await
}

#[tauri::command]
pub async fn show_all_overlays(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<Vec<MetricType>, String> {
    OverlayManager::show_all(&state, &service).await
}

#[tauri::command]
pub async fn hide_all_overlays(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::hide_all(&state, &service).await
}

// ─────────────────────────────────────────────────────────────────────────────
// Move Mode and Status
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn toggle_move_mode(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::toggle_move_mode(&state, &service).await
}

#[tauri::command]
pub async fn toggle_raid_rearrange(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::toggle_rearrange(&state, &service).await
}

#[tauri::command]
pub async fn list_system_fonts() -> Result<Vec<String>, String> {
    Ok(baras_overlay::available_font_families())
}

/// 5–30 FPS
#[tauri::command]
pub async fn set_overlay_fps(fps: u8, service: State<'_, ServiceHandle>) -> Result<(), String> {
    OverlayManager::set_fps(&service, fps).await
}

#[tauri::command]
pub async fn get_overlay_status(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<OverlayStatus, String> {
    let (move_mode, offscreen) = {
        let s = state.lock().map_err(|e| e.to_string())?;
        let offscreen = s.offscreen.iter().map(|k| k.config_key().to_string()).collect();
        (s.move_mode, offscreen)
    };
    let config = service.config().await;
    Ok(OverlayStatus {
        enabled: config.overlay_settings.enabled_types().into_iter().collect(),
        overlays_visible: config.overlay_behavior.overlays_visible,
        move_mode,
        rearrange_mode: service.shared.rearrange_mode.load(Ordering::SeqCst),
        auto_hidden: service.shared.auto_hide.is_auto_hidden(),
        raid_auto_hidden: service.shared.auto_hide.is_hidden(OverlayType::Raid),
        offscreen,
    })
}

#[tauri::command]
pub async fn get_screens() -> Result<Vec<Screen>, String> {
    let monitors = baras_overlay::get_all_monitors();
    Ok(monitors
        .into_iter()
        .map(|m| Screen {
            id: m.id,
            x: m.x,
            y: m.y,
            width: m.width,
            height: m.height,
            is_primary: m.is_primary,
        })
        .collect())
}

// ─────────────────────────────────────────────────────────────────────────────
// Settings Refresh
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn refresh_overlay_settings(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    OverlayManager::refresh_settings(&state, &service, true).await
}

#[tauri::command]
pub async fn reset_overlay_position(
    key: String,
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<(), String> {
    OverlayManager::reset_position(&key, &state, &service).await
}

#[tauri::command]
pub async fn reset_offscreen_overlays(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<(), String> {
    OverlayManager::reset_offscreen(&state, &service).await
}

#[tauri::command]
pub async fn preview_overlay_settings(
    settings: OverlaySettings,
    overlay_state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    let config = service.config().await;
    let european = config.european_number_format;
    let (overlays, grid_changed): (Vec<_>, _) = {
        let mut s = overlay_state.lock().map_err(|e| e.to_string())?;
        let shown = &s.preview.as_ref().unwrap_or(&config.overlay_settings).raid_overlay;
        let grid_changed = RaidGridLayout::from_config(shown) != RaidGridLayout::from_config(&settings.raid_overlay);
        s.preview = Some(settings.clone());
        let overlays = s.all_overlays().into_iter().map(|(k, tx)| (k, tx.clone())).collect();
        (overlays, grid_changed)
    };

    for (kind, tx) in overlays {
        let config_update = OverlayManager::create_config_update(kind, &settings, european);
        tx.send(OverlayCommand::UpdateConfig(config_update));
        for cmd in OverlayManager::frame_commands(kind, &settings) {
            tx.send(cmd);
        }
        // Re-grown or re-placed slots start empty
        if grid_changed && matches!(kind, OverlayType::Raid) {
            service.refresh_raid_frames().await;
        }
    }

    Ok(true)
}

/// Returns the labels of requested overlays that are not enabled.
#[tauri::command]
pub async fn preview_overlay_entry(
    request: baras_types::preview::OverlayPreviewRequest,
    overlay_state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
    icon_cache: State<'_, Option<std::sync::Arc<baras_overlay::icons::IconCache>>>,
    audio_tx: State<'_, crate::audio::AudioSender>,
) -> Result<Vec<&'static str>, String> {
    crate::preview::start(
        request,
        service.shared.clone(),
        overlay_state.inner().clone(),
        icon_cache.inner().clone(),
        audio_tx.inner().clone(),
    )
    .await
}

// ─────────────────────────────────────────────────────────────────────────────
// Raid Registry Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn detect_raid_names(
    state: State<'_, SharedOverlayState>,
    service: State<'_, ServiceHandle>,
) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return Err("Raid frame OCR name recognition is not supported on macOS".into());
    }
    if !service.config().await.ocr_enabled {
        return Err("Raid frame OCR name recognition is turned off in Settings".into());
    }
    crate::hotkeys::request_raid_name_detection(&state).await;
    Ok(())
}

#[tauri::command]
pub async fn clear_raid_registry(service: State<'_, ServiceHandle>) -> Result<(), String> {
    service.clear_raid_registry().await;
    Ok(())
}
