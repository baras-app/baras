use crate::overlay::{OverlayCommand, OverlayManager, OverlayType, SharedOverlayState};
use crate::service::ServiceHandle;
use tauri::Emitter;
use tracing::{error, info, warn};

#[cfg(target_os = "linux")]
use futures_util::StreamExt;

#[cfg(target_os = "linux")]
pub fn is_wayland() -> bool {
    std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v == "wayland")
            .unwrap_or(false)
}

/// XDG format: modifiers uppercase (CTRL, ALT, SHIFT, LOGO), keys lowercase:
/// "CommandOrControl+Shift+H" -> "CTRL+SHIFT+h"
#[cfg(target_os = "linux")]
fn convert_key_format(tauri_key: &str) -> String {
    tauri_key
        .split('+')
        .map(|part| {
            let part_lower = part.to_lowercase();
            match part_lower.as_str() {
                "commandorcontrol" | "control" | "ctrl" => "CTRL",
                "command" | "super" | "meta" => "LOGO", // XDG name for Super/Windows
                "alt" => "ALT",
                "shift" => "SHIFT",
                // Numpad digits use XKB keysym names in the portal spec
                key => {
                    return match key.strip_prefix("numpad") {
                        Some(d) => format!("KP_{d}"),
                        None => key.to_owned(),
                    };
                }
            }
            .to_owned()
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Runs until an error occurs or the app closes.
#[cfg(target_os = "linux")]
async fn try_portal_shortcuts(
    _app_handle: tauri::AppHandle,
    overlay_state: SharedOverlayState,
    service_handle: ServiceHandle,
) -> Result<(), ashpd::Error> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};

    let config = service_handle.config().await;
    let hotkeys = &config.hotkeys;

    let mut converted_keys = Vec::new();
    let mut shortcuts = Vec::new();

    if let Some(ref key) = hotkeys.toggle_visibility {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("toggle-visibility", "Toggle overlay visibility")
                .preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }
    if let Some(ref key) = hotkeys.toggle_move_mode {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("toggle-move-mode", "Toggle move mode")
                .preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }
    if let Some(ref key) = hotkeys.toggle_rearrange_mode {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("toggle-rearrange", "Toggle rearrange mode")
                .preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }
    if let Some(ref key) = hotkeys.toggle_operation_timer {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("toggle-operation-timer", "Toggle operation timer")
                .preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }
    if let Some(ref key) = hotkeys.toggle_live_mode {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("toggle-live-mode", "Go live").preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }
    if let Some(ref key) = hotkeys.detect_raid_names {
        let converted = convert_key_format(key);
        converted_keys.push(converted);
        shortcuts.push(
            NewShortcut::new("detect-raid-names", "Detect raid frame names")
                .preferred_trigger(converted_keys.last().unwrap().as_str()),
        );
    }

    if shortcuts.is_empty() {
        info!("No hotkeys configured, skipping portal registration");
        return Ok(());
    }

    // xdg-desktop-portal 1.18+ rejects GlobalShortcuts sessions from
    // non-sandboxed apps without an app id; registration is a no-op in a sandbox.
    // Best-effort: requires a matching .desktop entry, and older portals lack
    // the Registry interface entirely — session creation below still decides.
    if let Err(e) = ashpd::register_host_app("com.pdubs.io".parse().unwrap()).await {
        warn!("Could not register host app id with portal: {e}");
    }

    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session(Default::default()).await?;

    // May show a permission dialog on first run
    let _response = portal
        .bind_shortcuts(&session, &shortcuts, None, Default::default())
        .await?
        .response()?;

    info!("Registered {} global shortcuts via portal", shortcuts.len());

    // The stream must be polled in a separate task
    tauri::async_runtime::spawn(async move {
        // Dropping it closes the portal session
        let _session = session;
        match portal.receive_activated().await {
            Ok(mut activated) => {
                while let Some(activation) = activated.next().await {
                    let shortcut_id = activation.shortcut_id();
                    let state = overlay_state.clone();
                    let handle = service_handle.clone();

                    match shortcut_id {
                        "toggle-visibility" => {
                            tauri::async_runtime::spawn(async move {
                                toggle_visibility_hotkey(state, handle).await;
                            });
                        }
                        "toggle-move-mode" => {
                            tauri::async_runtime::spawn(async move {
                                toggle_move_mode_hotkey(state, handle).await;
                            });
                        }
                        "toggle-rearrange" => {
                            tauri::async_runtime::spawn(async move {
                                toggle_rearrange_mode_hotkey(state, handle).await;
                            });
                        }
                        "toggle-operation-timer" => {
                            tauri::async_runtime::spawn(async move {
                                toggle_operation_timer_hotkey(handle).await;
                            });
                        }
                        "toggle-live-mode" => {
                            tauri::async_runtime::spawn(async move {
                                toggle_live_mode_hotkey(handle).await;
                            });
                        }
                        "detect-raid-names" => {
                            tauri::async_runtime::spawn(async move {
                                detect_raid_names_hotkey(state, handle).await;
                            });
                        }
                        _ => {
                            warn!("Unknown shortcut ID: {}", shortcut_id);
                        }
                    }
                }

                warn!("Global shortcuts activation stream ended");
            }
            Err(e) => {
                error!("Failed to create global shortcuts activation stream: {}", e);
            }
        }
    });

    Ok(())
}

pub fn spawn_register_hotkeys(
    app_handle: tauri::AppHandle,
    overlay_state: SharedOverlayState,
    service_handle: ServiceHandle,
) {
    #[cfg(target_os = "linux")]
    if is_wayland() {
        info!("Detected Wayland, attempting to register shortcuts via XDG portal");

        let app = app_handle.clone();
        let state = overlay_state.clone();
        let handle = service_handle.clone();

        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;

            if let Err(e) = try_portal_shortcuts(app.clone(), state, handle).await {
                let error_msg = format!("{}", e);
                warn!(
                    "GlobalShortcuts portal not available: {}. \
                     Hotkeys will not work. Configure shortcuts in your compositor settings instead.",
                    error_msg
                );

                let _ = app.emit("hotkeys-unavailable", error_msg);
            }
        });
        return;
    }

    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        let config = service_handle.config().await;
        let hotkeys = &config.hotkeys;

        let global_shortcut = app_handle.global_shortcut();

        if let Some(ref key_str) = hotkeys.toggle_visibility {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let state = overlay_state.clone();
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let state = state.clone();
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            toggle_visibility_hotkey(state, handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register visibility hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered visibility hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid visibility hotkey format");
            }
        }

        if let Some(ref key_str) = hotkeys.toggle_move_mode {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let state = overlay_state.clone();
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let state = state.clone();
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            toggle_move_mode_hotkey(state, handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register move mode hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered move mode hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid move mode hotkey format");
            }
        }

        if let Some(ref key_str) = hotkeys.toggle_rearrange_mode {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let state = overlay_state.clone();
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let state = state.clone();
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            toggle_rearrange_mode_hotkey(state, handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register rearrange mode hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered rearrange mode hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid rearrange mode hotkey format");
            }
        }

        if let Some(ref key_str) = hotkeys.toggle_operation_timer {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            toggle_operation_timer_hotkey(handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register operation timer hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered operation timer hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid operation timer hotkey format");
            }
        }

        if let Some(ref key_str) = hotkeys.toggle_live_mode {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            toggle_live_mode_hotkey(handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register go live hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered go live hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid go live hotkey format");
            }
        }

        // No capture backend on macOS: don't grab a system-wide key combo
        // for an action that cannot run.
        #[cfg(not(target_os = "macos"))]
        if let Some(ref key_str) = hotkeys.detect_raid_names {
            if let Ok(shortcut) = key_str.parse::<Shortcut>() {
                let state = overlay_state.clone();
                let handle = service_handle.clone();

                if let Err(e) = global_shortcut.on_shortcut(shortcut, move |_app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let state = state.clone();
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            detect_raid_names_hotkey(state, handle).await;
                        });
                    }
                }) {
                    error!(error = %e, hotkey = %key_str, "Failed to register raid name detection hotkey");
                } else {
                    info!(hotkey = %key_str, "Registered raid name detection hotkey");
                }
            } else {
                warn!(hotkey = %key_str, "Invalid raid name detection hotkey format");
            }
        }
    });
}

/// With auto-hide active, show_all() records intent but spawns nothing; a toast tells the user.
async fn toggle_visibility_hotkey(overlay_state: SharedOverlayState, service_handle: ServiceHandle) {
    let any_running = overlay_state.lock().map(|s| s.any_running()).unwrap_or(false);

    if any_running {
        let _ = OverlayManager::hide_all(&overlay_state, &service_handle).await;
    } else {
        let _ = OverlayManager::show_all(&overlay_state, &service_handle).await;
        if service_handle.shared.auto_hide.is_auto_hidden() {
            let _ = service_handle.app_handle.emit("overlays-auto-hidden-toast", ());
        }
    }
}

async fn toggle_move_mode_hotkey(overlay_state: SharedOverlayState, service: ServiceHandle) {
    // Same path as the button, so a lock saves the overlays dragged
    let _ = OverlayManager::toggle_move_mode(&overlay_state, &service).await;
}

/// No-op in historical mode: only live gameplay drives the timer
async fn toggle_operation_timer_hotkey(service: ServiceHandle) {
    if !service.is_live_tailing() {
        return;
    }

    let is_running = service.is_operation_timer_running();

    if is_running {
        if let Err(e) = service.stop_operation_timer().await {
            error!(error = %e, "Failed to stop operation timer via hotkey");
        }
    } else {
        if let Err(e) = service.start_operation_timer().await {
            error!(error = %e, "Failed to start operation timer via hotkey");
        }
    }
}

async fn toggle_live_mode_hotkey(service: ServiceHandle) {
    if !service.is_live_tailing() {
        info!("Go Live hotkey pressed, resuming live tailing");
        if let Err(e) = service.resume_live_tailing().await {
            error!(error = %e, "Failed to resume live tailing via hotkey");
        }
    }
}

#[cfg(not(target_os = "macos"))]
async fn detect_raid_names_hotkey(overlay_state: SharedOverlayState, service: ServiceHandle) {
    if service.config().await.ocr_enabled {
        request_raid_name_detection(&overlay_state).await;
    }
}

/// Nothing happens while that overlay is not running.
pub async fn request_raid_name_detection(overlay_state: &SharedOverlayState) {
    let raid_tx = {
        let state = overlay_state.lock().unwrap_or_else(|p| p.into_inner());
        if !state.is_running(OverlayType::Raid) {
            return;
        }
        state.get_tx(OverlayType::Raid).cloned()
    };
    if let Some(tx) = raid_tx {
        let _ = tx.send(OverlayCommand::DetectRaidNames).await;
    }
}

async fn toggle_rearrange_mode_hotkey(overlay_state: SharedOverlayState, service: ServiceHandle) {
    let _ = OverlayManager::toggle_rearrange(&overlay_state, &service).await;
}
