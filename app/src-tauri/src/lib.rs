//! BARAS - Combat log parser for Star Wars: The Old Republic
//!
//! This is the Tauri application entry point. The architecture:
//!
//! - `commands/` - All Tauri commands (overlay, service, profiles)
//! - `state/` - Application state (SharedState, RaidSlotRegistry)
//! - `service/` - Combat service (background log processing)
//! - `overlay/` - Overlay management (OverlayManager, spawn, state)
//! - `router` - Routes service updates to overlay threads
//! - `hotkeys` - Global hotkey registration (not supported on Wayland)

mod audio;
mod commands;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod hotkeys;
mod logging;
pub mod overlay;
mod preview;

mod router;
pub mod service;
pub mod state;
mod stream_overlay;
mod tray;
#[cfg(desktop)]
mod updater;

use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use audio::create_audio_channel;
use overlay::{OverlayManager, OverlayState, SharedOverlayState};
use router::spawn_overlay_router;
use service::{CombatService, OverlayUpdate, ServiceHandle};
use tauri::Manager;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// Debug builds started with this set ignore the saved window size (`just dev-small`)
#[cfg(debug_assertions)]
const SKIP_WINDOW_STATE_ENV: &str = "BARAS_SKIP_WINDOW_STATE";

/// `just ui-record`: a debug build started with this set runs the named script
/// in the page before the frontend starts (it records ui-check's fixture)
#[cfg(debug_assertions)]
const UI_RECORD_SCRIPT_ENV: &str = "BARAS_UI_RECORD_SCRIPT";

#[cfg(debug_assertions)]
fn ui_record_plugin() -> Option<tauri::plugin::TauriPlugin<tauri::Wry>> {
    let script = std::fs::read_to_string(std::env::var_os(UI_RECORD_SCRIPT_ENV)?).ok()?;
    Some(tauri::plugin::Builder::new("ui-record").js_init_script(script).build())
}

fn window_state_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let builder = tauri_plugin_window_state::Builder::default().with_state_flags(window_state_flags());
    #[cfg(debug_assertions)]
    let builder = if std::env::var_os(SKIP_WINDOW_STATE_ENV).is_some() {
        builder.with_denylist(&["main"])
    } else {
        builder
    };
    builder.build()
}

/// Shrink a window larger than its monitor to fit it. The default 1400x860, or
/// a size saved on a bigger screen, is larger than a 1080p monitor at 150%
/// scaling (1280x720 logical) and would open partly off it.
fn fit_to_monitor(window: &tauri::WebviewWindow) {
    let (Ok(Some(monitor)), Ok(outer), Ok(inner), Ok(pos)) = (
        window.current_monitor(),
        window.outer_size(),
        window.inner_size(),
        window.outer_position(),
    ) else {
        return;
    };
    // The usable area (without the taskbar). Compare the inner size: on Windows the outer
    // size includes invisible resize borders, so a window stretched to the full work area
    // height measures a few pixels taller than it and would be moved on every launch
    let area = monitor.work_area();
    if inner.width <= area.size.width && inner.height <= area.size.height {
        return;
    }
    // `set_size` takes the inner size, so the title bar and borders come off the area
    let frame = (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height));
    let fitted = tauri::PhysicalSize::new(
        area.size.width.saturating_sub(frame.0).min(inner.width),
        area.size.height.saturating_sub(frame.1).min(inner.height),
    );
    let _ = window.set_size(fitted);
    // Keep the saved position, only pulling the window back inside the work area
    let max_x = area.position.x + (area.size.width - (fitted.width + frame.0).min(area.size.width)) as i32;
    let max_y = area.position.y + (area.size.height - (fitted.height + frame.1).min(area.size.height)) as i32;
    let _ = window.set_position(tauri::PhysicalPosition::new(
        pos.x.clamp(area.position.x, max_x),
        pos.y.clamp(area.position.y, max_y),
    ));
}

/// Returns the window state flags to save/restore.
///
/// On Wayland, POSITION is excluded because the compositor controls window placement
/// (set_position is a no-op / protocol violation).
/// MAXIMIZED and FULLSCREEN are excluded on all platforms to avoid restoring the app
/// into those states on launch.
fn window_state_flags() -> StateFlags {
    let mut flags = StateFlags::SIZE | StateFlags::VISIBLE | StateFlags::DECORATIONS;

    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|v| v == "wayland")
                .unwrap_or(false);
        if !is_wayland {
            flags |= StateFlags::POSITION;
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        flags |= StateFlags::POSITION;
    }

    flags
}

/// Auto-show all enabled overlays on startup (if overlays_visible is true)
fn spawn_auto_show_overlays(overlay_state: SharedOverlayState, service_handle: ServiceHandle) {
    tauri::async_runtime::spawn(async move {
        // Small delay to let everything initialize
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;

        let config = service_handle.config().await;

        // Only show overlays if global visibility is enabled
        if !config.overlay_settings.overlays_visible {
            return;
        }

        // Seed the game_running state before any overlay decisions.
        // The continuous process monitor will take over once tailing starts.
        let game_running = service::process_monitor::is_game_running().await.unwrap_or(true); // safe default: assume running if check fails
        service_handle
            .shared
            .game_running
            .store(game_running, std::sync::atomic::Ordering::SeqCst);

        // If "hide when not live" is enabled, check whether the session is actually live.
        // The initial file parse may have completed during our delay, revealing a stale
        // or empty session. In that case, skip showing overlays and mark the auto-hide
        // as active so they restore when the session becomes live.
        if config.overlay_settings.hide_when_not_live && service_handle.shared.is_session_not_live().await {
            service_handle.shared.auto_hide.set_session_not_live(true);
            service_handle.shared.auto_hide.set_not_live(true);
            return;
        }

        // Use OverlayManager to show all enabled overlays
        let _ = OverlayManager::show_all(&overlay_state, &service_handle).await;
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // SAFETY: first thing in the process, before logging or the runtime spawn
    // a thread; it only sets an environment variable.
    unsafe { baras_raid_ocr::configure_threads() };

    // Initialize logging FIRST - guard must outlive app for buffered log flushing
    let _logging_guard = logging::init();

    // DataFusion's query planner/optimizer recurses over the logical plan, and the
    // deep multi-CTE queries behind the Data Explorer "Charts" tab overflow the
    // default 2 MB tokio worker-thread stack on DataFusion 54. Register a runtime
    // with larger worker stacks BEFORE any async_runtime usage so all Tauri command
    // handlers (where queries run) get the headroom.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(16 * 1024 * 1024) // 16 MB
        .build()
        .expect("failed to build tokio runtime");
    tauri::async_runtime::set(runtime.handle().clone());
    // Leak the runtime so it lives for the whole app lifetime (matches Tauri's own
    // default-runtime ownership; avoids dropping it while tasks are still in flight).
    std::mem::forget(runtime);

    // Create shared overlay state
    let overlay_state = Arc::new(Mutex::new(OverlayState::default()));
    let web_overlay_server = stream_overlay::WebOverlayServer::default();

    let mut builder = tauri::Builder::default();

    // Single instance plugin - must be registered FIRST to catch duplicate launches early
    // A redirected config directory is a development copy: let it run beside
    // the installed one instead of handing focus to it.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if !baras_core::paths::is_overridden() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Focus existing window when second instance attempts to launch
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }

    #[cfg(debug_assertions)]
    let builder = match ui_record_plugin() {
        Some(plugin) => builder.plugin(plugin),
        None => builder,
    };

    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(window_state_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup({
            let overlay_state = overlay_state.clone();
            let web_overlay_server = web_overlay_server.clone();
            move |app| {
                // The saved size is restored by now: keep it on the screen
                if let Some(window) = app.get_webview_window("main") {
                    fit_to_monitor(&window);
                }

                // Create channel for overlay updates
                let (overlay_tx, overlay_rx) = mpsc::channel::<OverlayUpdate>(256);

                // Create channel for audio events; sender is also managed as
                // state so commands can trigger previews
                let (audio_tx, audio_rx) = create_audio_channel();
                app.handle().manage(audio_tx.clone());

                // Clear old parquet data from previous sessions
                if let Err(e) = baras_core::storage::clear_data_dir() {
                    tracing::error!(error = %e, "Failed to clear data directory");
                }

                // Scan font coverage off the main thread so the settings font picker fills instantly
                std::thread::spawn(baras_overlay::available_font_families);

                // Create and spawn the combat service (includes audio service)
                let (service, handle, icon_cache) =
                    CombatService::new(app.handle().clone(), overlay_tx, audio_tx, audio_rx);
                tauri::async_runtime::spawn(service.run());

                // Store the service handle for commands
                app.handle().manage(handle.clone());
                app.handle().manage(icon_cache.clone());

                // Restore the optional web overlay server before native
                // overlays are auto-shown and publish their first frames.
                {
                    let service_handle = handle.clone();
                    let server = web_overlay_server.clone();
                    tauri::async_runtime::spawn(async move {
                        if service_handle.config().await.web_overlay_enabled
                            && let Err(error) = server.start().await
                        {
                            tracing::error!(error = %error, "Failed to restore web overlay server");
                        }
                    });
                }

                // Spawn the overlay update router (needs service handle for registry updates)
                spawn_overlay_router(
                    overlay_rx,
                    overlay_state.clone(),
                    handle.clone(),
                    handle.shared.clone(),
                    icon_cache,
                );

                // Auto-show enabled overlays on startup
                spawn_auto_show_overlays(overlay_state.clone(), handle.clone());

                // Register global hotkeys (not supported on Wayland)
                hotkeys::spawn_register_hotkeys(app.handle().clone(), overlay_state.clone(), handle);

                // Set up system tray
                let _ = tray::setup_tray(app.handle());
                #[cfg(target_os = "linux")]
                desktop_entry::repair_if_stale();

                // Check for updates in background
                #[cfg(desktop)]
                updater::spawn_update_check(app.handle().clone());

                Ok(())
            }
        })
        .manage(overlay_state)
        .manage(web_overlay_server)
        .manage(updater::PendingUpdate::default())
        .on_window_event(|window, event| {
            // Minimize to tray on close instead of quitting (if enabled)
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Check if minimize_to_tray is enabled
                let minimize_to_tray = window
                    .app_handle()
                    .try_state::<ServiceHandle>()
                    .map(|handle| tauri::async_runtime::block_on(async { handle.config().await.minimize_to_tray }))
                    .unwrap_or(true);

                if minimize_to_tray {
                    // Save window state before hiding (plugin only auto-saves on exit)
                    let _ = window.app_handle().save_window_state(window_state_flags());
                    // Hide the window instead of closing
                    let _ = window.hide();
                    // Prevent the default close behavior
                    api.prevent_close();
                }
                // If minimize_to_tray is false, allow normal close (app quits)
            }
        })
        .invoke_handler(tauri::generate_handler![
            // Overlay commands
            commands::show_overlay,
            commands::hide_overlay,
            commands::hide_all_overlays,
            commands::show_all_overlays,
            commands::apply_not_live_auto_hide,
            commands::toggle_move_mode,
            commands::toggle_raid_rearrange,
            commands::list_system_fonts,
            commands::set_ui_zoom,
            commands::set_overlay_font_family,
            commands::set_overlay_fps,
            commands::get_overlay_status,
            commands::refresh_overlay_settings,
            commands::reset_overlay_position,
            commands::preview_overlay_settings,
            commands::preview_overlay_entry,
            commands::set_web_overlay_enabled,
            commands::clear_raid_registry,
            commands::detect_raid_names,
            commands::start_operation_timer,
            commands::stop_operation_timer,
            commands::reset_operation_timer,
            commands::enable_screen_capture,
            // Service commands
            commands::get_log_files,
            commands::refresh_log_index,
            commands::restart_watcher,
            commands::get_log_directory_size,
            commands::get_log_file_count,
            commands::refresh_file_sizes,
            commands::set_archive_directory,
            commands::retry_archive_move,
            commands::pick_archive_directory,
            commands::get_archive_directory,
            commands::is_onedrive_path,
            commands::get_watching_status,
            commands::get_config,
            commands::update_config,
            commands::is_wayland_session,
            commands::get_active_file,
            commands::get_session_info,
            commands::get_encounter_history,
            commands::get_pull_history_overview,
            commands::get_boss_pulls,
            commands::get_pvp_matches,
            commands::get_dummy_parses,
            commands::get_operation_runs,
            commands::get_operation_run,
            commands::get_session_run_links,
            commands::set_run_meta,
            commands::start_history_backfill,
            commands::cancel_history_backfill,
            commands::get_history_status,
            commands::get_character_roster,
            commands::save_character,
            commands::delete_character,
            commands::restore_character,
            commands::get_lockout_reset_hour,
            commands::set_lockout_reset_hour,
            commands::add_manual_lock,
            commands::clear_manual_lock,
            commands::set_encounter_parsely_link,
            commands::set_log_parsely_link,
            commands::get_library,
            commands::set_log_favorite,
            commands::set_log_meta,
            commands::remove_run_tag_for_log,
            commands::set_pull_hidden,
            commands::get_retained_content,
            commands::set_retained_content,
            commands::preview_log_cleanup,
            commands::run_log_cleanup,
            commands::restore_log,
            commands::delete_logs,
            commands::archive_logs,
            // File browser commands
            commands::open_historical_file,
            commands::resume_live_tailing,
            commands::is_live_tailing,
            commands::list_sound_files,
            commands::pick_audio_file,
            commands::preview_sound,
            commands::preview_tts,
            commands::pick_log_directory,
            // Profile commands
            commands::get_profile_names,
            commands::get_active_profile,
            commands::save_profile,
            commands::load_profile,
            commands::delete_profile,
            commands::rename_profile,
            commands::get_default_profiles_per_role,
            commands::set_default_profile_for_role,
            // Encounter editor commands
            commands::get_area_index,
            commands::fetch_area_bosses,
            commands::create_area,
            commands::create_boss,
            commands::delete_boss,
            commands::delete_area,
            commands::create_encounter_item,
            commands::update_encounter_item,
            commands::set_all_timer_roles,
            commands::delete_encounter_item,
            commands::duplicate_encounter_timer,
            commands::update_boss_notes,
            commands::update_boss_maps,
            commands::update_boss_enabled,
            commands::update_boss_is_final_boss,
            commands::get_area_bosses_for_notes,
            commands::select_boss_notes,
            // Encounter export/import
            commands::export_encounter_toml,
            commands::save_export_file,
            commands::read_import_file,
            commands::preview_import_encounter,
            commands::import_encounter_toml,
            // Effect editor commands
            commands::get_effect_definitions,
            commands::update_effect_definition,
            commands::set_effect_toggles,
            commands::create_effect_definition,
            commands::delete_effect_definition,
            commands::get_icon_preview,
            commands::get_mirror_abilities,
            // Effect export/import
            commands::export_effects_toml,
            commands::preview_import_effects,
            commands::import_effects_toml,
            // Parsely upload
            commands::upload_to_parsely,
            commands::query_parsely_percentiles,
            commands::query_dummy_parse,
            commands::query_parsely_ttk_ratings,
            commands::upload_encounter_to_parsely,
            // URL opening
            commands::open_url,
            // Query commands
            commands::query_breakdown,
            commands::query_entity_breakdown,
            commands::query_raid_overview,
            commands::query_dps_over_time,
            commands::query_group_over_time,
            commands::query_effect_uptime_by_target,
            commands::query_defensive_windows,
            commands::query_raid_debuffs,
            commands::query_replay,
            commands::query_replay_timers,
            commands::get_replay_maps,
            commands::get_replay_map_image,
            commands::get_boss_map_pages,
            commands::get_replay_map_storage,
            commands::clear_replay_maps,
            commands::query_threat_report,
            commands::query_hps_over_time,
            commands::query_ehps_over_time,
            commands::query_dtps_over_time,
            commands::query_eht_over_time,
            commands::query_hp_over_time,
            commands::query_effect_uptime,
            commands::query_effect_windows,
            commands::query_combat_log,
            commands::query_combat_log_count,
            commands::query_combat_log_find,
            commands::query_source_names,
            commands::query_target_names,
            commands::query_player_deaths,
            commands::query_death_recap,
            commands::query_npc_health,
            commands::query_rotation,
            commands::query_ability_usage,
            commands::query_damage_taken_summary,
            commands::query_encounter_timeline,
            // Updater
            #[cfg(desktop)]
            #[cfg(desktop)]
            updater::install_update,
            // Changelog
            commands::get_changelog,
            commands::mark_changelog_viewed,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
