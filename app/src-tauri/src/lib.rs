#![cfg_attr(not(test), warn(clippy::print_stdout, clippy::print_stderr))]

mod audio;
mod commands;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod hotkeys;
mod logging;
mod mailbox;
mod main_window;
pub mod overlay;
mod paths;
mod preview;

mod router;
pub mod service;
pub mod state;
mod stream_overlay;
mod tray;
#[cfg(desktop)]
mod updater;
mod web_process;

use std::sync::{Arc, Mutex};

use audio::create_audio_channel;
use overlay::{OverlayManager, OverlayState, SharedOverlayState};
use router::spawn_overlay_router;
use service::{CombatService, OverlayUpdate, ServiceHandle};
use tauri::Manager;
use tauri_plugin_window_state::StateFlags;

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

/// Wayland: no POSITION, the compositor places windows (set_position is a protocol violation).
/// MAXIMIZED and FULLSCREEN are never restored on launch.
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

fn spawn_auto_show_overlays(overlay_state: SharedOverlayState, service_handle: ServiceHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;

        // Seed game_running before any overlay decisions; the process monitor takes over once tailing starts.
        let game_running = service::process_monitor::is_game_running().await.unwrap_or(true); // safe default: assume running if check fails
        service_handle
            .shared
            .game_running
            .store(game_running, std::sync::atomic::Ordering::SeqCst);

        // The initial parse may have finished during the delay: an auto-hide it calls for
        // is applied first, and show_all then records the intent without spawning
        OverlayManager::reconcile_auto_hide(&overlay_state, &service_handle).await;
        if service_handle.config().await.overlay_behavior.overlays_visible
            && let Err(e) = OverlayManager::show_all(&overlay_state, &service_handle).await
        {
            tracing::error!(error = e, "Overlays not shown at startup");
        }
    });
}

/// BEFORE any async_runtime usage. DataFusion's planner recurses over the logical plan, and the
/// deep multi-CTE Charts queries overflow the default 2 MB worker stack.
fn init_async_runtime() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(16 * 1024 * 1024)
        .build()
        .expect("failed to build tokio runtime");
    tauri::async_runtime::set(runtime.handle().clone());
    // Leaked like Tauri's own default runtime: never dropped while tasks are in flight.
    std::mem::forget(runtime);
}

fn setup(
    app: &mut tauri::App,
    overlay_state: SharedOverlayState,
    web_overlay_server: stream_overlay::WebOverlayServer,
) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    {
        prevent_app_nap();
        main_window::hide_after_fullscreen(app.handle());
    }

    let (overlay_tx, overlay_rx) = mailbox::mailbox::<OverlayUpdate>("overlay updates", 256);

    let (audio_tx, audio_rx) = create_audio_channel();
    app.handle().manage(audio_tx.clone());

    if let Err(e) = baras_core::session_folders::clear_data_dir() {
        tracing::warn!(error = %e, "Old fight data not removed");
    }
    if let Err(e) = baras_core::session_folders::clear_compare_dir() {
        tracing::warn!(error = %e, "Old compare data not removed");
    }

    // Off the main thread so the settings font picker fills instantly
    std::thread::spawn(baras_overlay::available_font_families);

    let (service, handle, icon_cache) = CombatService::new(app.handle().clone(), overlay_tx, audio_tx, audio_rx);
    tauri::async_runtime::spawn(service.run());

    app.handle().manage(handle.clone());
    app.handle().manage(icon_cache.clone());

    // Before native overlays are auto-shown and publish their first frames.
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

    spawn_overlay_router(
        overlay_rx,
        overlay_state.clone(),
        handle.clone(),
        handle.shared.clone(),
        icon_cache,
    );

    spawn_auto_show_overlays(overlay_state.clone(), handle.clone());

    // Not supported on Wayland
    hotkeys::spawn_register_hotkeys(app.handle().clone(), overlay_state.clone(), handle);

    if let Err(e) = tray::setup_tray(app.handle()) {
        tracing::error!(error = %e, "Failed to add the tray icon");
    }
    #[cfg(not(target_os = "macos"))]
    web_process::watch(app.handle());
    #[cfg(target_os = "linux")]
    desktop_entry::repair_if_stale();
    #[cfg(windows)]
    remove_stale_app_exe();

    #[cfg(desktop)]
    updater::spawn_update_check(app.handle().clone());

    Ok(())
}

/// Pre-rename installs shipped `app.exe`. The installer's own delete fails while the old process is
/// still exiting, leaving shortcuts that launch the stale build. Runs from the installed
/// `baras.exe` only (next to `uninstall.exe`), so dev builds and other folders are untouched.
#[cfg(windows)]
fn remove_stale_app_exe() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    let stale = dir.join("app.exe");
    if exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("baras.exe"))
        && dir.join("uninstall.exe").is_file()
        && stale.is_file()
    {
        match std::fs::remove_file(&stale) {
            Ok(()) => tracing::info!(path = %baras_engine::shown(&stale), "Removed stale app.exe"),
            Err(e) => tracing::warn!(error = %e, "Failed to remove stale app.exe"),
        }
    }
}

/// App Nap would slow log reading and delay audio alerts while no window is visible. Sleep stays allowed.
#[cfg(target_os = "macos")]
fn prevent_app_nap() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Reading the live combat log"),
    );
    // Lasts until its token is released
    std::mem::forget(activity);
}

fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    #[cfg(desktop)]
    if let tauri::WindowEvent::Focused(true) = event {
        updater::recheck_if_stale(window.app_handle());
    }
    if let tauri::WindowEvent::CloseRequested { api, .. } = event
        && tray::close_to_tray()
    {
        main_window::hide(window.app_handle());
        api.prevent_close();
    }
}

/// WebKitGTK 2.54 aborts its page process, freezing the window, when an element with a pending
/// accessibility update is removed (closing a menu or dialog). Any desktop app that turns the
/// accessibility bus on triggers it. A value set by the user wins, for screen readers.
///
/// # Safety
/// No other thread may be running yet.
#[cfg(target_os = "linux")]
unsafe fn keep_webkit_off_accessibility_bus() {
    const VAR: &str = "WEBKIT_A11Y_BUS_ADDRESS";
    if std::env::var_os(VAR).is_none() {
        unsafe { std::env::set_var(VAR, "unix:path=/dev/null") };
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // SAFETY: first thing in the process, before logging or the runtime spawn
    // a thread; it only sets an environment variable.
    unsafe { baras_raid_ocr::configure_threads() };
    #[cfg(target_os = "linux")]
    // SAFETY: as above
    unsafe {
        keep_webkit_off_accessibility_bus()
    };

    #[cfg(target_os = "macos")]
    let problems = baras_core::mac_folders::bring_over();
    let environment = baras_core::log_folder::environment::init(std::env::args().skip(1));

    let context = tauri::generate_context!();
    logging::start(context.config().version.as_deref());
    #[cfg(target_os = "macos")]
    for problem in problems {
        tracing::warn!(reason = problem, "Old BARAS folder not brought over completely");
    }
    if let Err(e) = environment {
        tracing::error!(error = e, "Folder of the game environment not created");
    }

    init_async_runtime();

    let overlay_state = Arc::new(Mutex::new(OverlayState::default()));
    let web_overlay_server = stream_overlay::WebOverlayServer::default();

    let mut builder = tauri::Builder::default();

    // Registered FIRST to catch duplicate launches early. A redirected config directory is a
    // development copy: let it run beside the installed one instead of handing focus to it.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if !baras_core::paths::is_overridden() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            main_window::show(app);
        }));
    }

    #[cfg(debug_assertions)]
    let builder = match ui_record_plugin() {
        Some(plugin) => builder.plugin(plugin),
        None => builder,
    };
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|page| web_process::died(page.app_handle(), "terminated"));

    builder
        .plugin(logging::page_log_plugin())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(window_state_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup({
            let overlay_state = overlay_state.clone();
            let web_overlay_server = web_overlay_server.clone();
            move |app| setup(app, overlay_state, web_overlay_server)
        })
        .manage(overlay_state)
        .manage(web_overlay_server)
        .manage(updater::PendingUpdate::default())
        .on_window_event(on_window_event)
        .invoke_handler(invoke_handler())
        .build(context)
        .expect("error while running tauri application")
        .run(|_app, event| match event {
            // Dock icon clicked. `has_visible_windows` counts overlays, so it can't tell
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => main_window::show(_app),
            tauri::RunEvent::Exit => tracing::info!("BARAS closed"),
            _ => {}
        });
}

fn invoke_handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        logging::log_from_page,
        commands::show_overlay,
        commands::hide_overlay,
        commands::hide_all_overlays,
        commands::show_all_overlays,
        commands::toggle_move_mode,
        commands::toggle_raid_rearrange,
        commands::list_system_fonts,
        commands::set_ui_zoom,
        commands::review_tips,
        commands::set_overlay_fps,
        commands::get_overlay_status,
        commands::get_screens,
        commands::refresh_overlay_settings,
        commands::reset_overlay_position,
        commands::reset_offscreen_overlays,
        commands::preview_overlay_settings,
        commands::preview_overlay_entry,
        commands::set_web_overlay_enabled,
        commands::clear_raid_registry,
        commands::detect_raid_names,
        commands::start_operation_timer,
        commands::stop_operation_timer,
        commands::reset_operation_timer,
        commands::enable_screen_capture,
        commands::get_log_files,
        commands::restart_watcher,
        commands::refresh_file_sizes,
        commands::set_archive_directory,
        commands::get_game_environments,
        commands::add_game_environment,
        commands::delete_game_environment,
        commands::open_config_folder,
        commands::switch_game_environment,
        commands::retry_archive_move,
        commands::pick_archive_directory,
        commands::get_archive_directory,
        commands::is_onedrive_path,
        commands::get_watching_status,
        commands::get_folder_problem,
        commands::get_config,
        commands::update_config,
        commands::is_wayland_session,
        commands::get_failed_hotkeys,
        commands::get_active_file,
        commands::get_session_info,
        commands::get_encounter_history,
        commands::show_fight_on_overlays,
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
        commands::toggle_geared,
        commands::set_conquest,
        commands::get_lockout_reset_hour,
        commands::set_lockout_reset_hour,
        commands::add_manual_lock,
        commands::clear_manual_lock,
        commands::set_encounter_parsely_link,
        commands::set_log_parsely_link,
        commands::set_area_parsely_link,
        commands::get_area_uploads,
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
        commands::open_historical_file,
        commands::resume_live_tailing,
        commands::is_live_tailing,
        commands::list_sound_files,
        commands::pick_audio_file,
        commands::preview_sound,
        commands::preview_tts,
        commands::list_tts_voices,
        commands::pick_log_directory,
        commands::get_profile_names,
        commands::get_active_profile,
        commands::save_profile,
        commands::load_profile,
        commands::delete_profile,
        commands::rename_profile,
        commands::set_profile_match,
        commands::set_default_profile,
        commands::get_area_index,
        commands::get_encounter_problems,
        commands::get_effect_problems,
        commands::get_unreadable_files,
        commands::get_timer_overlay_counts,
        commands::fetch_area_bosses,
        commands::create_area,
        commands::create_boss,
        commands::delete_boss,
        commands::delete_area,
        commands::create_encounter_item,
        commands::update_encounter_item,
        commands::reset_timer_preference_fields,
        commands::take_timer_prefs_notice,
        commands::set_all_timer_roles,
        commands::set_timer_sounds,
        commands::delete_encounter_item,
        commands::update_boss_notes,
        commands::update_boss_maps,
        commands::update_boss_enabled,
        commands::update_boss_is_final_boss,
        commands::get_area_bosses_for_notes,
        commands::select_boss_notes,
        commands::export_encounter_toml,
        commands::save_export_file,
        commands::copy_text,
        commands::read_clipboard_text,
        commands::copy_encounter_item,
        commands::paste_encounter_item,
        commands::read_import_file,
        commands::preview_import_encounter,
        commands::import_encounter_toml,
        commands::get_effect_definitions,
        commands::update_effect_definition,
        commands::edit_effects_in_bulk,
        commands::create_effect_definition,
        commands::delete_effect_definition,
        commands::get_icon_preview,
        commands::get_icon_by_name,
        commands::get_ability_names,
        commands::get_talent_tree,
        commands::get_talent_picks,
        commands::set_talent_picks,
        commands::get_mirror_abilities,
        commands::export_effects_toml,
        commands::preview_import_effects,
        commands::import_effects_toml,
        commands::upload_to_parsely,
        commands::query_parsely_percentiles,
        commands::query_dummy_parse,
        commands::query_parsely_ttk_ratings,
        commands::copy_encounter_summary,
        commands::copy_run_summary,
        commands::upload_encounter_to_parsely,
        commands::open_url,
        commands::query_breakdown,
        commands::query_entity_breakdown,
        commands::query_raid_overview,
        commands::query_entity_time_series,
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
        commands::compare_candidates,
        commands::compare_pulls,
        commands::compare_players,
        commands::compare_replay,
        #[cfg(desktop)]
        updater::install_update,
        commands::get_changelog,
        commands::mark_changelog_viewed,
    ]
}
