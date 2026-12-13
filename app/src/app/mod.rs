#![allow(non_snake_case)]

use dioxus::prelude::*;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::api::{self, BossNotesInfo};
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::history::scroll::use_paged;
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{
    AlacrityPill, BossNotesMenu, CharactersPanel, ContributorsModal, DataExplorerPanel, EffectEditorPanel,
    EncounterEditorPanel, FileOpenBanner, HistoryPanel, NavMenu, OpTimerControl, OverlayToggle, ParselyUploadModal,
    SessionStatusChip, SettingsPanel, SettingsSection, TipCard, ToastFrame, ToastSeverity, use_file_opener_provider,
    use_parsely_upload, use_parsely_upload_provider, use_profile_switch_guard, use_toast, use_toast_provider,
};
use crate::types::{
    AreaVisitInfo, LogFileInfo, MainTab, MetricType, OverlaySettings, OverlayStepPatch, OverlayType, SessionInfo,
    UiSessionState, UpdateInfo,
};

mod helpers;
mod recommended_setup;
mod settings;

use helpers::{OVERLAY_CATEGORIES, apply_status, is_macos, set_overlay_enabled};
use recommended_setup::RecommendedSetup;
use settings::SettingsPage;

const FILE_LIST: &str = "file-browser-list";
const NO_DATA_HELP_URL: &str = "https://baras-app.github.io/#no-data";
/// The views behind the header's Statistics tab
const STATS_TABS: [MainTab; 4] = [
    MainTab::BossStats,
    MainTab::RaidSummaries,
    MainTab::PvpStats,
    MainTab::DummyStats,
];

static CSS: Asset = asset!("/assets/styles.css");
static DATA_EXPLORER_CSS: Asset = asset!("/assets/data-explorer.css");
static HISTORY_CSS: Asset = asset!("/assets/history.css");
static COMPARE_CSS: Asset = asset!("/assets/compare.css");
static REPLAY_CSS: Asset = asset!("/assets/replay.css");
static CHARACTERS_CSS: Asset = asset!("/assets/characters.css");
static THEMES_DIR: Asset = asset!("/assets/themes", AssetOptions::folder());
/// Font Awesome 6.5.1 Free, shipped as a folder so its CSS finds `../webfonts/`
static FONT_AWESOME: Asset = asset!("/assets/fontawesome", AssetOptions::folder());
static LOGO: Asset = asset!("/assets/logo.png");
static LOGO_SANTA: Asset = asset!("/assets/logo-santa.png");
static FONT: Asset = asset!("/assets/StarJedi.ttf");

/// The header mascot: wears a Santa hat through December (local time)
fn header_logo() -> Asset {
    if js_sys::Date::new_0().get_month() == 11 {
        LOGO_SANTA
    } else {
        LOGO
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// App Component
// ─────────────────────────────────────────────────────────────────────────────

pub fn App() -> Element {
    // Initialize toast system at app root
    let _toast_manager = use_toast_provider();
    // Initialize Parsely upload modal at app root
    let _parsely_upload_manager = use_parsely_upload_provider();
    // Get parsely upload manager for use in event handlers
    let mut parsely_upload = use_parsely_upload();

    // Overlay state
    // Config keys of the enabled overlays
    let mut overlays_enabled = use_signal(HashSet::<String>::new);
    // Operation timer state from Tauri events
    let mut op_timer_secs = use_signal(|| 0u64);
    let mut op_timer_running = use_signal(|| false);
    let mut op_timer_name = use_signal(|| None::<String>);
    let mut overlays_visible = use_signal(|| true);
    let mut move_mode = use_signal(|| false);
    let mut rearrange_mode = use_signal(|| false);
    let mut auto_hidden = use_signal(|| false);
    // Config keys of overlays found off screen when shown
    let mut offscreen = use_signal(Vec::<String>::new);
    // Holds a profile switch while the settings panel has unsaved edits
    let profile_guard = use_profile_switch_guard();

    // Directory and file state
    let mut log_directory = use_signal(String::new);
    // A non-Live game environment is named in the header, so its logs never pass for Live
    let game_env = use_resource(|| async { api::get_game_environments().await.active });
    let mut active_file = use_signal(String::new);
    let mut is_watching = use_signal(|| false);
    // Root-owned: the file opener's `spawn_forever` task writes it
    let mut is_live_tailing = use_hook(|| Signal::new_in_scope(true, ScopeId::ROOT));
    // UI Session State - unified state that persists across tab switches
    let mut ui_state = use_signal(UiSessionState::default);
    let opener = use_file_opener_provider(is_live_tailing, ui_state);
    let mut session_info = use_signal(|| None::<SessionInfo>);
    let mut session_ended = use_signal(|| false); // True when player logged out but data preserved

    // Boss notes selector state
    let mut area_bosses = use_signal(Vec::<BossNotesInfo>::new);
    let selected_boss_id = use_signal(|| None::<String>);

    // File browser state
    let mut file_browser_open = use_signal(|| false);
    let mut log_files = use_signal(Vec::<LogFileInfo>::new);
    let mut log_files_loaded = use_signal(|| false);
    let mut upload_status = use_signal(HashMap::<String, (bool, String)>::new); // path -> (success, message)
    let mut file_browser_filter = use_signal(String::new);
    let mut hide_small_log_files = use_signal(|| true);
    // Hundreds of rows built in one go held up the drawer's first paint past its slide-in
    let file_paged = use_paged("");

    let theme = crate::theme::use_theme();
    let display = crate::display::use_display();
    crate::shortcuts::use_app_shortcuts(ui_state, theme);
    // Render reads only this, so explorer filter and sort writes to `ui_state` don't re-render App
    let active_tab = use_memo(move || ui_state.read().active_tab);
    // The statistics view to reopen from the header's Statistics tab
    let mut last_stats = use_signal(|| MainTab::BossStats);
    use_effect(move || {
        let tab = active_tab();
        if STATS_TABS.contains(&tab) {
            last_stats.set(tab);
        }
    });
    // The editors and the overlay settings stay mounted (hidden) once opened, so
    // unsaved edits survive a visit to another tab; nothing mounts before its first visit
    let mut opened_tabs = use_signal(Vec::<MainTab>::new);
    use_effect(move || {
        let tab = active_tab();
        if !opened_tabs.peek().contains(&tab) {
            opened_tabs.write().push(tab);
        }
    });
    let kept = move |tab: MainTab| active_tab() == tab || opened_tabs.read().contains(&tab);
    let shown = move |tab: MainTab| {
        if active_tab() == tab {
            "display: contents"
        } else {
            "display: none"
        }
    };

    // Other UI state (not part of session persistence)
    let mut overlay_settings = use_signal(OverlaySettings::default);
    let mut selected_overlay_tab = use_signal(|| "dps".to_string());
    let mut settings_section = use_signal(|| SettingsSection::Global);
    // Gear on an overlay toggle: show that overlay's options in the settings panel
    let open_overlay_settings = move |key: &'static str| {
        selected_overlay_tab.set(key.to_string());
        settings_section.set(SettingsSection::Overlays);
    };
    // Overlay whose options the panel currently shows, for the gear highlight
    let drawer_overlay = if settings_section() == SettingsSection::Overlays {
        selected_overlay_tab()
    } else {
        String::new()
    };

    // Application settings
    let mut european_number_format = use_signal(|| false);
    // Raid frame OCR name recognition, as set in Settings (never available on macOS)
    let mut ocr_enabled = use_signal(|| false);
    crate::components::compare::use_compare_provider();
    let mut pending_steps = use_context_provider(|| Signal::new(Vec::<OverlayStepPatch>::new()));
    // An overlay's move-mode step button changed one setting; the backend already saved it
    api::use_tauri_payload("overlay-step", move |patch: OverlayStepPatch| {
        let _ = pending_steps.try_write().map(|mut w| w.push(patch.clone()));
        let _ = overlay_settings.try_write().map(|mut w| patch.apply(&mut w));
    });
    let mut app_version = use_signal(String::new);

    // Update state
    let mut update_available = use_signal(|| None::<UpdateInfo>);
    let mut update_installing = use_signal(|| false);

    // Changelog state
    let mut changelog_open = use_signal(|| false);
    let tip_ctl = use_context_provider(|| crate::tips::TipCtl {
        tip: Signal::new(None),
        review: Signal::new(false),
    });
    let (mut tip, mut review_tips) = (tip_ctl.tip, tip_ctl.review);
    let mut changelog_html = use_signal(String::new);
    let mut contributors_open = use_signal(|| false);
    let mut screen_capture_permission_open = use_signal(|| false);
    let mut screen_capture_starting = use_signal(|| false);
    let mut screen_capture_error = use_signal(|| None::<String>);

    // Profile state
    let mut profile_names = use_signal(Vec::<String>::new);
    let mut active_profile = use_signal(|| None::<String>);

    // Parsely settings
    let mut parsely_guilds = use_signal(Vec::<String>::new);
    let mut parsely_selected_guild = use_signal(|| None::<String>);

    // ─────────────────────────────────────────────────────────────────────────
    // Initial Load
    // ─────────────────────────────────────────────────────────────────────────

    use_future(move || async move {
        if let Some(config) = api::get_config().await {
            log_directory.set(config.log_directory.clone());
            overlay_settings.set(config.overlay_settings);
            profile_names.set(config.profiles.iter().map(|p| p.name.clone()).collect());
            active_profile.set(config.active_profile_name);
            hide_small_log_files.set(config.hide_small_log_files);
            european_number_format.set(config.european_number_format);
            ocr_enabled.set(config.ocr_enabled && !is_macos());
            theme.load(&config.display.theme, &config.display.color_vision);
            if api::review_tips().await {
                review_tips.set(true);
                tip.set(Some(crate::tips::neighbour(&config.tips.last_tip, true)));
            } else if config.display.show_tips
                && let Some(t) = crate::tips::pick(&config.tips, &crate::tips::today())
            {
                tip.set(Some(t));
                // Shown as it appears, so closing it still moves to the next tip tomorrow
                spawn(async move {
                    let _ = api::patch_config(move |c| {
                        c.tips.last_day = crate::tips::today();
                        c.tips.last_tip = t.id.to_string();
                    })
                    .await;
                });
            }
            display.load(config.display.clone());
            parsely_guilds.set(config.parsely.guilds);
            parsely_selected_guild.set(config.parsely.selected_guild);
            // UI preferences - now in unified state
            ui_state.write().data_explorer.show_only_bosses = config.show_only_bosses;
            ui_state.write().data_explorer.hide_percentiles = config.hide_percentiles;
            ui_state.write().history.filter.flashpoints = config.raid_summaries_include_flashpoints;
            ui_state.write().history.filter.min_pull_secs = config.history_min_pull_secs;
            ui_state.write().history.filter.live_patch = config.history_live_patch;
            ui_state.write().history.pvp_full_only = config.pvp_full_matches_only;
            ui_state.write().history.pvp_min_secs = config.pvp_min_match_secs;
            ui_state.write().data_explorer.auto_live = config.data_explorer_auto_live;
            ui_state.write().data_explorer.overview_columns = config.overview_columns.clone();
            ui_state.write().combat_log.show_ids = config.show_log_ids;
            ui_state.write().european_number_format = config.european_number_format;
            ui_state.write().parsely_percentiles = config.parsely_percentiles;
        }

        app_version.set(api::get_app_version().await);

        // Fetch log files list for Latest/Current display
        let result = api::get_log_files().await;
        if let Ok(files) = serde_wasm_bindgen::from_value::<Vec<LogFileInfo>>(result) {
            log_files.set(files);
        }
        log_files_loaded.set(true);

        is_watching.set(api::get_watching_status().await);
        if let Some(file) = api::get_active_file().await {
            active_file.set(file);
        }

        if let Some(status) = api::get_overlay_status().await {
            apply_status(
                status,
                &mut overlays_enabled,
                &mut overlays_visible,
                &mut move_mode,
                &mut rearrange_mode,
                &mut auto_hidden,
                &mut offscreen,
            );
        }

        session_info.set(api::get_session_info().await);
    });

    // Listen for file changes
    api::use_tauri_event("active-file-changed", move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Some(path) = payload.as_string()
        {
            // Use try_write to handle signal being dropped when component unmounts
            let _ = active_file.try_write().map(|mut w| *w = path);
        }
    });

    api::use_tauri_event("screen-capture-permission-required", move |_event: JsValue| {
        let _ = screen_capture_error.try_write().map(|mut value| *value = None);
        let _ = screen_capture_permission_open
            .try_write()
            .map(|mut value| *value = true);
    });

    // Listen for log file changes (event-driven from watcher)
    api::use_tauri_event("log-files-changed", move |_event: JsValue| {
        // Use spawn_local for JS callbacks (no Dioxus runtime context available)
        spawn_local(async move {
            let result = api::get_log_files().await;
            if let Ok(files) = serde_wasm_bindgen::from_value::<Vec<LogFileInfo>>(result) {
                let _ = log_files.try_write().map(|mut w| *w = files);
            }
        });
    });

    // Listen for session updates (event-driven from backend signals)
    use_future(move || async move {
        // Initial fetch on mount
        session_info.set(api::get_session_info().await);
        is_watching.set(api::get_watching_status().await);
        is_live_tailing.set(api::is_live_tailing().await);
        // Also fetch initial boss list for current area
        area_bosses.set(api::get_area_bosses_for_notes().await);

        // Listen for updates (no more polling!)
        let closure = Closure::new(move |event: JsValue| {
            // The parse is done. `active-file-changed` fires before it starts, and a
            // second open of the same log during the parse is deduplicated by the
            // backend without another event, so clearing there left the banner up.
            if js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
                .ok()
                .and_then(|p| p.as_string())
                .as_deref()
                == Some("FileLoaded")
                && let Ok(path) = active_file.try_peek()
            {
                opener.loaded(&path);
            }
            // Use spawn_local for JS callbacks (no Dioxus runtime context available)
            spawn_local(async move {
                let info = api::get_session_info().await;
                let watching = api::get_watching_status().await;
                let tailing = api::is_live_tailing().await;
                // Clear session_ended flag if we have new player data
                if info.as_ref().is_some_and(|i| i.player_name.is_some()) {
                    let _ = session_ended.try_write().map(|mut w| *w = false);
                }
                let _ = session_info.try_write().map(|mut w| *w = info);
                let _ = is_watching.try_write().map(|mut w| *w = watching);
                let _ = is_live_tailing.try_write().map(|mut w| *w = tailing);
                // Refresh boss list for current area (in case area changed)
                let bosses = api::get_area_bosses_for_notes().await;
                let _ = area_bosses.try_write().map(|mut w| *w = bosses);
            });
        });
        api::tauri_listen("session-updated", &closure).await;
        closure.forget();
    });

    // Listen for profile auto-switch events (profile match conditions)
    api::use_tauri_event("profile-auto-switched", move |_event: JsValue| {
        spawn_local(async move {
            // Refresh profile state from backend
            let names = api::get_profile_names().await;
            let active = api::get_active_profile().await;
            let _ = profile_names.try_write().map(|mut w| *w = names);
            let _ = active_profile.try_write().map(|mut w| *w = active);
            // Refresh overlay settings to match the newly loaded profile
            if let Some(cfg) = api::get_config().await {
                let _ = overlay_settings.try_write().map(|mut w| *w = cfg.overlay_settings);
            }
            api::refresh_overlay_settings().await;
            if let Some(status) = api::get_overlay_status().await {
                apply_status(
                    status,
                    &mut overlays_enabled,
                    &mut overlays_visible,
                    &mut move_mode,
                    &mut rearrange_mode,
                    &mut auto_hidden,
                    &mut offscreen,
                );
            }
        });
    });

    // Periodic refresh for live session duration (every 60 seconds)
    use_future(move || async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(60_000).await;
            // Only refresh if live tailing (duration ticks for live sessions)
            if is_live_tailing() {
                spawn_local(async move {
                    let info = api::get_session_info().await;
                    let _ = session_info.try_write().map(|mut w| *w = info);
                });
            }
        }
    });

    // Listen for Parsely upload completion (to update inline UI status)
    use_future(move || async move {
        if let Some(window) = web_sys::window() {
            let closure = Closure::<dyn Fn(web_sys::Event)>::new(move |_event: web_sys::Event| {
                spawn_local(async move {
                    let global = js_sys::global();
                    if let Ok(data) = js_sys::Reflect::get(&global, &"__parsely_upload_result".into())
                        && let Some(data_str) = data.as_string()
                    {
                        // Parse format: "path|success|message"
                        let parts: Vec<&str> = data_str.splitn(3, '|').collect();
                        if parts.len() == 3 {
                            let path = parts[0].to_string();
                            let success = parts[1] == "true";
                            let message = parts[2].to_string();
                            let _ = upload_status.try_write().map(|mut w| {
                                w.insert(path, (success, message));
                            });
                        }
                        // Clear after reading
                        js_sys::Reflect::delete_property(&global, &"__parsely_upload_result".into()).ok();
                    }
                });
            });
            let _ =
                window.add_event_listener_with_callback("parsely-upload-complete", closure.as_ref().unchecked_ref());
            closure.forget();
        }
    });

    // Listen for session ended (player logged out, data preserved for upload)
    api::use_tauri_event("session-ended", move |_event: JsValue| {
        let _ = session_ended.try_write().map(|mut w| *w = true);
    });

    // Listen for new session started (reset UI state for fresh start)
    api::use_tauri_event("new-session-started", move |_event: JsValue| {
        // Reset session-specific state when a new file starts being parsed.
        // Preserves user preferences like show_only_bosses, show_ids, etc.
        let _ = ui_state.try_write().map(|mut w| w.reset_session());
        // Clear the "session ended" flag — a new session starting means
        // the previous logout/empty-file state is no longer relevant.
        let _ = session_ended.try_write().map(|mut w| *w = false);
    });

    // Listen for encounter focus requests (History tab → Data Explorer). Fires after
    // the file has loaded, so it lands after the new-session reset above. The Data
    // Explorer reads the selection from ui_state when it mounts on the tab switch.
    api::use_tauri_event("select-encounter", move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Some(id) = payload.as_f64()
        {
            let _ = ui_state.try_write().map(|mut state| {
                state.data_explorer.selected_encounter = Some(id as u32);
                state.active_tab = MainTab::DataExplorer;
            });
        }
    });

    // Listen for app updates
    api::use_tauri_event("update-available", move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Ok(info) = serde_wasm_bindgen::from_value::<UpdateInfo>(payload)
        {
            let _ = update_available.try_write().map(|mut w| *w = Some(info));
        }
    });

    // Listen for update failures
    let mut update_failed_toast = use_toast();
    api::use_tauri_event("update-failed", move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Some(msg) = payload.as_string()
        {
            update_failed_toast.show(format!("Update failed: {}", msg), ToastSeverity::Critical);
        }
        // Reset installing state so user can retry
        let _ = update_installing.try_write().map(|mut w| *w = false);
    });

    // Listen for hotkeys unavailable (Wayland portal failure)
    let mut hotkeys_toast = use_toast();
    api::use_tauri_event("hotkeys-unavailable", move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Some(msg) = payload.as_string()
        {
            hotkeys_toast.show(
                format!(
                    "Global hotkeys unavailable: {}. Configure shortcuts in compositor settings.",
                    msg
                ),
                ToastSeverity::Info,
            );
        }
    });

    // Listen for overlay status changes (from hotkeys or other sources)
    // This ensures UI buttons stay in sync when overlay state changes
    api::use_tauri_event("overlay-status-changed", move |_event: JsValue| {
        // Use spawn_local for JS callbacks (no Dioxus runtime context available)
        spawn_local(async move {
            if let Some(status) = api::get_overlay_status().await {
                // Use try_write for signals - safe outside Dioxus runtime context
                let _ = overlays_visible.try_write().map(|mut w| *w = status.overlays_visible);
                let _ = move_mode.try_write().map(|mut w| *w = status.move_mode);
                let _ = rearrange_mode.try_write().map(|mut w| *w = status.rearrange_mode);
                let _ = auto_hidden.try_write().map(|mut w| *w = status.auto_hidden);
                let _ = offscreen.try_write().map(|mut w| *w = status.offscreen);
            }
        });
    });

    // Listen for operation timer tick events
    api::use_tauri_event("operation-timer-tick", move |event: JsValue| {
        // event.payload has { elapsed_secs, is_running, operation_name }
        if let Ok(payload) = js_sys::Reflect::get(&event, &"payload".into()) {
            // try_write: this runs outside the Dioxus runtime, where .set() can panic
            if let Some(secs) = js_sys::Reflect::get(&payload, &"elapsed_secs".into())
                .ok()
                .and_then(|v| v.as_f64())
            {
                let _ = op_timer_secs.try_write().map(|mut w| *w = secs as u64);
            }
            if let Some(running) = js_sys::Reflect::get(&payload, &"is_running".into())
                .ok()
                .and_then(|v| v.as_bool())
            {
                let _ = op_timer_running.try_write().map(|mut w| *w = running);
            }
            let name = js_sys::Reflect::get(&payload, &"operation_name".into())
                .ok()
                .and_then(|v| v.as_string());
            let _ = op_timer_name.try_write().map(|mut w| *w = name);
        }
    });

    // Listen for auto-hidden toast events (from hotkey/tray show while auto-hidden)
    let mut auto_hidden_toast = use_toast();
    api::use_tauri_event("overlays-auto-hidden-toast", move |_event: JsValue| {
        auto_hidden_toast.show("Overlays are currently auto-hidden", ToastSeverity::Info);
    });

    // Result of a tray action: payload is `[message, ok]`
    let mut tray_toast = use_toast();
    api::use_tauri_event("tray-toast", move |event: JsValue| {
        let payload = js_sys::Reflect::get(&event, &"payload".into()).unwrap_or_default();
        let field = |i: u32| js_sys::Reflect::get_u32(&payload, i).unwrap_or_default();
        if let Some(message) = field(0).as_string() {
            let severity = if field(1).as_bool() == Some(true) {
                ToastSeverity::Success
            } else {
                ToastSeverity::Normal
            };
            tray_toast.show(message, severity);
        }
    });

    // Check for changelog on startup
    use_future(move || async move {
        let Some(response) = api::get_changelog(false).await else {
            return;
        };
        if response.first_run {
            // A new install has no use for release notes: start it at Basic Setup
            api::mark_changelog_viewed().await;
            ui_state.write().active_tab = MainTab::Overlays;
        } else if response.should_show
            && let Some(html) = response.html
        {
            changelog_html.set(html);
            changelog_open.set(true);
        }
    });

    // ─────────────────────────────────────────────────────────────────────────
    // Computed Values
    // ─────────────────────────────────────────────────────────────────────────

    let enabled_set = overlays_enabled();
    let is_on = |key: &str| enabled_set.contains(key);
    let raid_on = is_on("raid");
    let pvp_metrics = MetricType::pvp();
    let any_enabled = OVERLAY_CATEGORIES
        .iter()
        .flat_map(|(_, defs)| defs.iter())
        .any(|d| is_on(d.key))
        || MetricType::all().iter().any(|m| is_on(m.config_key()))
        || is_on("enemy_frames");
    let is_visible = overlays_visible();
    let is_move_mode = move_mode();
    let is_rearrange = rearrange_mode();
    let watching = is_watching();
    let live_tailing = is_live_tailing();
    let current_file = active_file();

    // Session state for the session tab
    let session = session_info();
    let has_player = session
        .as_ref()
        .map(|s| s.player_name.as_ref().is_some_and(|n| !n.is_empty()))
        .unwrap_or(false);
    let show_empty_state = !has_player;

    // Auto-hide state is provided by the backend as the single source of truth
    let overlays_auto_hidden = auto_hidden();
    // Amber treatment for the whole status row when the view is not live
    let status_historical = !live_tailing || session_ended() || session.as_ref().is_some_and(|s| s.stale_session);
    // When the session ran: shown at the end of the collapsible row
    let h12 = crate::display::clock_12h();
    let session_time_text = session.as_ref().and_then(|s| {
        let start = s.session_start.as_deref()?;
        Some(if session_ended() || s.stale_session {
            crate::display::date_clock(h12, start)
        } else if live_tailing {
            format!("since {}", crate::display::clock_iso(h12, start, false))
        } else {
            match &s.session_end {
                Some(end) => format!(
                    "{} – {}",
                    crate::display::date_clock(h12, start),
                    crate::display::date_clock(h12, end)
                ),
                None => crate::display::date_clock(h12, start),
            }
        })
    });

    // Enabled counts for the category card headers on the Overlays page
    let metrics_on = MetricType::all()
        .iter()
        .filter(|m| !pvp_metrics.contains(m) && is_on(m.config_key()))
        .count();
    let metrics_total = MetricType::all().len() - pvp_metrics.len();
    let enemy_frames_on = is_on("enemy_frames");
    let pvp_scorecard_on = is_on("pvp_scorecard");
    let pvp_on = usize::from(enemy_frames_on)
        + usize::from(pvp_scorecard_on)
        + pvp_metrics.iter().filter(|m| is_on(m.config_key())).count();
    let pvp_total = 2 + pvp_metrics.len();

    // Session status chip actions (shared by every session bar variant)
    let restart_watcher = move |_| {
        let mut toast = use_toast();
        spawn(async move {
            match api::restart_watcher().await {
                Ok(()) => is_live_tailing.set(true),
                Err(err) => toast.show(
                    format!("Couldn't restart the log watcher: {err}"),
                    ToastSeverity::Normal,
                ),
            }
        });
    };
    let resume_live = move |_| {
        let mut toast = use_toast();
        spawn(async move {
            if let Err(err) = api::resume_live_tailing().await {
                toast.show(format!("Failed to resume live tailing: {}", err), ToastSeverity::Normal);
            } else {
                is_live_tailing.set(true);
            }
        });
    };

    // ─────────────────────────────────────────────────────────────────────────
    // Render
    // ─────────────────────────────────────────────────────────────────────────

    rsx! {
        link { rel: "stylesheet", href: CSS }
        link { rel: "stylesheet", href: DATA_EXPLORER_CSS }
        link { rel: "stylesheet", href: HISTORY_CSS }
        link { rel: "stylesheet", href: COMPARE_CSS }
        link { rel: "stylesheet", href: REPLAY_CSS }
        link { rel: "stylesheet", href: CHARACTERS_CSS }
        // Themes after the components: a theme's component overrides win ties
        for t in crate::theme::THEMES {
            link { key: "{t.id}", rel: "stylesheet", href: "{THEMES_DIR}/{t.id}.css" }
        }
        link { rel: "stylesheet", href: "{THEMES_DIR}/factions.css" }
        link { rel: "stylesheet", href: "{THEMES_DIR}/color-vision.css" }
        link { rel: "stylesheet", href: "{FONT_AWESOME}/css/all.min.css" }
        style { "@font-face {{ font-family: 'StarJedi'; src: url('{FONT}') format('truetype'); font-display: block; font-weight: normal; font-style: normal; }}" }

        main { class: "container",
            // Header
            header { class: "app-header",
                div { class: "header-bar",
                    div { class: "header-content",
                        h1 { "BARAS" }
                        img { class: "header-logo", src: header_logo(), alt: "BARAS mascot" }
                        if let Some(src) = crate::theme::emblem((theme.choice)()) {
                            img { class: "header-emblem", src, alt: "" }
                        }
                        if let Some(Some(env)) = game_env() {
                            span { class: "header-env", title: "Game environment: {env} (change in Settings)",
                                "{env}"
                            }
                        }
                    }
                    // Navigation: the views as tabs, statistics behind a menu
                    div { class: "header-nav",
                        div { class: "header-tabs",
                            button {
                                class: if active_tab() == MainTab::DataExplorer { "tab-btn active" } else { "tab-btn" },
                                title: "Pull breakdowns for currently selected file",
                                onclick: move |_| ui_state.write().active_tab = MainTab::DataExplorer,
                                i { class: "fa-solid fa-magnifying-glass-chart" }
                                span { class: "tab-label", " Analysis" }
                            }
                            button {
                                class: if active_tab() == MainTab::Overlays { "tab-btn active" } else { "tab-btn" },
                                title: "Enable, arrange and customize overlays",
                                onclick: move |_| ui_state.write().active_tab = MainTab::Overlays,
                                i { class: "fa-solid fa-layer-group" }
                                span { class: "tab-label", " Overlays" }
                            }
                            for (tab, icon, label, tip) in [
                                (MainTab::EncounterBuilder, "fa-solid fa-stopwatch", "Timers", "Boss timers, phases, challenges and more"),
                                (MainTab::Effects, "fa-solid fa-heart-pulse", "Effects", "HoTs, DoTs, DCDs and other effects that are tracked across all encounters"),
                            ] {
                                button {
                                    class: if active_tab() == tab { "tab-btn active" } else { "tab-btn" },
                                    title: tip,
                                    onclick: move |_| ui_state.write().active_tab = tab,
                                    i { class: icon }
                                    span { class: "tab-label", " {label}" }
                                }
                            }
                            // One tab for the four statistics views: the page itself
                            // carries the switch between them, and this reopens the last one
                            button {
                                class: if STATS_TABS.contains(&active_tab()) { "tab-btn active" } else { "tab-btn" },
                                title: "Boss statistics, raid summaries, PvP and dummy parses",
                                onclick: move |_| ui_state.write().active_tab = last_stats(),
                                i { class: "fa-solid fa-chart-column" }
                                span { class: "tab-label", " Statistics" }
                            }
                            for (tab, icon, label, tip) in [
                                (MainTab::LogManagement, "fa-solid fa-folder-tree", "Logs", "Manage log files"),
                                (MainTab::Characters, "fa-solid fa-users", "Characters", "Track character information and lockouts"),
                            ] {
                                button {
                                    class: if active_tab() == tab { "tab-btn active" } else { "tab-btn" },
                                    title: tip,
                                    onclick: move |_| ui_state.write().active_tab = tab,
                                    i { class: icon }
                                    span { class: "tab-label", " {label}" }
                                }
                            }
                        }
                    }
                    // Update notice, the log files drawer, Settings and the More menu
                    div { class: "header-meta",
                        div { class: "header-version-group",
                            // Only an available update earns header space; the version and
                            // changelog live in the More menu
                            if let Some(ref update) = update_available() {
                                // Update available - show clickable notification
                                button {
                                    class: if update_installing() { "header-version update-available updating" } else { "header-version update-available" },
                                    title: update.notes.as_deref().unwrap_or("Update available"),
                                    disabled: update_installing(),
                                    onclick: move |_| {
                                        update_installing.set(true);
                                        let mut toast = use_toast();
                                        spawn(async move {
                                            if let Err(e) = api::install_update().await {
                                                toast.show(format!("Update failed: {}", e), ToastSeverity::Critical);
                                                update_installing.set(false);
                                            }
                                        });
                                    },
                                    if update_installing() {
                                        i { class: "fa-solid fa-spinner fa-spin" }
                                        " Updating..."
                                    } else {
                                        i { class: "fa-solid fa-arrow-up" }
                                        " Update" span { class: "update-long", " Available!" }
                                    }
                                }
                            }
                            button {
                                class: if file_browser_open() { "header-files-btn active" } else { "header-files-btn" },
                                title: if file_browser_open() { "Close log files (L)" } else { "Browse log files (L)" },
                                "data-shortcut": "l",
                                onclick: move |_| {
                                    // Second click closes the drawer again
                                    if file_browser_open() {
                                        file_browser_open.set(false);
                                        return;
                                    }
                                    file_browser_open.set(true);
                                    spawn(async move {
                                        api::refresh_file_sizes().await;
                                        let result = api::get_log_files().await;
                                        if let Ok(files) = serde_wasm_bindgen::from_value::<Vec<LogFileInfo>>(result) {
                                            log_files.set(files);
                                        }
                                    });
                                },
                                i { class: "fa-solid fa-folder-open" }
                            }
                            button {
                                class: if active_tab() == MainTab::Settings { "header-files-btn active" } else { "header-files-btn" },
                                title: "Settings: log directory, hotkeys, audio and application options",
                                onclick: move |_| ui_state.write().active_tab = MainTab::Settings,
                                i { class: "fa-solid fa-gear" }
                            }
                            // Everything else: theme, help links, contributors, changelog
                            NavMenu {
                                label: "More",
                                icon: "fa-solid fa-ellipsis-vertical",
                                icon_only: true,
                                button_class: "header-files-btn",
                                align_right: true,
                                items: vec![],
                                actions: vec![
                                    ("fa-solid fa-palette", format!("Theme: {}", crate::theme::label((theme.choice)())),
                                        "Next theme (Ctrl+] / Ctrl+[ from anywhere; pick one in Settings)",
                                        EventHandler::new(move |_| theme.step(true))),
                                    if theme.is_light() {
                                        ("fa-solid fa-moon", "Switch to dark themes".into(), "Ctrl+\\ from anywhere",
                                            EventHandler::new(move |_| theme.flip()))
                                    } else {
                                        ("fa-solid fa-sun", "Switch to light themes".into(), "Ctrl+\\ from anywhere",
                                            EventHandler::new(move |_| theme.flip()))
                                    },
                                    ("fa-solid fa-circle-question", "Documentation".into(), "Documentation & Help",
                                        EventHandler::new(|_| { spawn(api::open_url("https://baras-app.github.io/#faq")); })),
                                    ("fa-brands fa-discord", "Discord".into(), "Questions, bugs, or feedback",
                                        EventHandler::new(|_| { spawn(api::open_url("https://discord.gg/zmtkYkhSM4")); })),
                                    ("fa-brands fa-github", "GitHub".into(), "Source code",
                                        EventHandler::new(|_| { spawn(api::open_url("https://github.com/baras-app/baras")); })),
                                    ("fa-solid fa-heart", "Contributors".into(), "The people behind BARAS",
                                        EventHandler::new(move |_| contributors_open.set(true))),
                                    ("fa-solid fa-scroll", format!("Changelog (v{})", app_version()), "Release notes for every version",
                                        EventHandler::new(move |_| {
                                            spawn(async move {
                                                if let Some(html) = api::get_changelog(true).await.and_then(|r| r.html) {
                                                    changelog_html.set(html);
                                                }
                                                changelog_open.set(true);
                                            });
                                        })),
                                ],
                                state: ui_state,
                            }
                        }
                    }
                }

                // Status row: overlay quick actions, then the session bar beside them
                div {
                    class: if status_historical { "status-row historical" } else { "status-row" },
                        div { class: "header-actions",
                            div { class: "header-overlay-controls",
                                button {
                                    class: if is_visible { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                                    title: if is_visible { "Hide overlays" } else { "Show overlays" },
                                    disabled: !any_enabled,
                                    onclick: move |_| {
                                        let mut toast = use_toast();
                                        spawn(async move {
                                            if api::toggle_visibility(is_visible).await {
                                                overlays_visible.set(!is_visible);
                                                if is_visible { move_mode.set(false); }
                                                if !is_visible && auto_hidden() {
                                                    toast.show("Overlays are currently auto-hidden".to_string(), ToastSeverity::Info);
                                                }
                                            }
                                        });
                                    },
                                    i { class: if is_visible { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                                }
                                if is_visible && !offscreen.read().is_empty() {
                                    button {
                                        class: "offscreen-alert",
                                        title: "Some overlays are off screen. Click to return them to their default positions",
                                        onclick: move |_| {
                                            let mut toast = use_toast();
                                            spawn(async move {
                                                match api::reset_offscreen_overlays().await {
                                                    Ok(_) => offscreen.set(Vec::new()),
                                                    Err(err) => toast.show(format!("Couldn't move overlays: {err}"), ToastSeverity::Normal),
                                                }
                                            });
                                        },
                                        i { class: "fa-solid fa-display" }
                                        " Off screen"
                                    }
                                }
                                if overlays_auto_hidden {
                                    span {
                                        class: "auto-hide-indicator",
                                        title: "Overlays auto-hidden (not live)",
                                        i { class: "fa-solid fa-eye-slash" }
                                        " Auto"
                                    }
                                }
                                button {
                                    class: if is_move_mode { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                                    title: if is_move_mode { "Lock overlays" } else { "Unlock overlays (move/resize)" },
                                    disabled: !is_visible || !any_enabled || is_rearrange || (overlays_auto_hidden && !is_move_mode),
                                    onclick: move |_| { let mut toast = use_toast(); spawn(async move {
                                        match api::toggle_move_mode().await {
                                            Ok(new_mode) => {
                                                move_mode.set(new_mode);
                                                if new_mode { rearrange_mode.set(false); }
                                            }
                                            Err(err) => toast.show(format!("Couldn't unlock overlays: {err}"), ToastSeverity::Normal),
                                        }
                                    }); },
                                    i { class: if is_move_mode { "fa-solid fa-lock-open" } else { "fa-solid fa-lock" } }
                                }
                                // Raid frame tools: only with the raid frames overlay enabled
                                if raid_on {
                                    span { class: "header-controls-divider" }
                                    button {
                                        class: if is_rearrange { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                                        title: "Rearrange raid frames",
                                        disabled: !is_visible || is_move_mode || overlays_auto_hidden,
                                        onclick: move |_| {
                                            let mut toast = use_toast();
                                            spawn(async move {
                                                match api::toggle_raid_rearrange().await {
                                                    Ok(new_mode) => rearrange_mode.set(new_mode),
                                                    Err(err) => toast.show(format!("Couldn't rearrange raid frames: {err}"), ToastSeverity::Normal),
                                                }
                                            });
                                        },
                                        i { class: "fa-solid fa-grip" }
                                    }
                                    if ocr_enabled() {
                                        button {
                                            class: "btn btn-header-overlay",
                                            title: "Read player names off the game's raid frames (OCR)",
                                            disabled: !is_visible || overlays_auto_hidden,
                                            onclick: move |_| {
                                                let mut toast = use_toast();
                                                spawn(async move {
                                                    if let Err(err) = api::detect_raid_names().await {
                                                        toast.show(format!("Couldn't run name recognition: {err}"), ToastSeverity::Normal);
                                                    }
                                                });
                                            },
                                            i { class: "fa-solid fa-users-viewfinder" }
                                        }
                                    }
                                    button {
                                        class: "btn btn-header-overlay",
                                        title: "Clear raid frame assignments",
                                        onclick: move |_| { spawn(async move { api::clear_raid_registry().await; }); },
                                        i { class: "fa-solid fa-eraser" }
                                    }
                                    span { class: "header-controls-divider" }
                                }
                                // Profile selector
                                // Re-keyed when a switch is held or settled, so the
                                // select shows the active profile, not the pick
                                for held in [profile_guard.is_pending()] {
                                select {
                                    key: "{held}",
                                    class: "header-profile-dropdown",
                                    title: "Switch overlay profile",
                                    value: active_profile().unwrap_or_default(),
                                    onchange: move |e| {
                                        let selected = e.value();
                                        if selected.is_empty() { return; }
                                        profile_guard.confirm(move |_| {
                                        let selected = selected.clone();
                                        let previous = active_profile();
                                        active_profile.set(Some(selected.clone()));
                                        let mut toast = use_toast();
                                        spawn(async move {
                                            if let Err(err) = api::load_profile(&selected).await {
                                                active_profile.set(previous);
                                                toast.show(format!("Failed to load profile: {}", err), ToastSeverity::Normal);
                                            } else {
                                                if let Some(cfg) = api::get_config().await {
                                                    overlay_settings.set(cfg.overlay_settings);
                                                }
                                                if let Some(status) = api::get_overlay_status().await {
                                                    apply_status(status, &mut overlays_enabled, &mut overlays_visible, &mut move_mode, &mut rearrange_mode, &mut auto_hidden, &mut offscreen);
                                                }
                                            }
                                        });
                                        });
                                    },
                                    for name in profile_names().iter() {
                                        option {
                                            value: "{name}",
                                            selected: active_profile().as_deref() == Some(name.as_str()),
                                            "{name}"
                                        }
                                    }
                                }
                                }
                            }
                        }
                    div { class: "status-row-session",
                        // ─────────────────────────────────────────────────────────────
                        // Collapsible Session Dashboard Bar (visible on all tabs)
                        // ─────────────────────────────────────────────────────────────

                        // Empty states: show status when no player data yet
                        if show_empty_state && !session.as_ref().is_some_and(|s| s.missing_area) {
                            div { class: "session-dashboard-bar",
                            div { class: "dashboard-toggle-row dashboard-empty-state",
                                if !live_tailing {
                                    i { class: "fa-solid fa-spinner fa-spin dashboard-status-icon" }
                                    span { class: "dashboard-empty-text", "Loading file..." }
                                } else if log_files().is_empty() {
                                    i { class: "fa-solid fa-triangle-exclamation dashboard-status-icon" }
                                    span { class: "dashboard-empty-text", "Ensure " }
                                    span {
                                        class: "settings-link",
                                        onclick: move |_| { spawn(api::open_url(NO_DATA_HELP_URL)); },
                                        "combat logging is enabled"
                                    }
                                    span { class: "dashboard-empty-text", " and " }
                                    span {
                                        class: "settings-link",
                                        onclick: move |_| ui_state.write().active_tab = MainTab::Settings,
                                        "log directory is set"
                                    }
                                } else if watching {
                                    i { class: "fa-solid fa-hourglass-half dashboard-status-icon" }
                                    span { class: "dashboard-empty-text", "Waiting for player..." }
                                } else {
                                    i { class: "fa-solid fa-inbox dashboard-status-icon" }
                                    span { class: "dashboard-empty-text", "No active session" }
                                }
                                SessionStatusChip { live_tailing, watching, prior: false, on_restart: restart_watcher, on_resume: resume_live }
                            }
                            }
                        }

                        // Incomplete log file warning
                        if session.as_ref().is_some_and(|s| s.missing_area) {
                            div { class: "session-dashboard-bar",
                                div { class: "dashboard-toggle-row dashboard-empty-state",
                                    i { class: "fa-solid fa-triangle-exclamation dashboard-status-icon warning" }
                                    if session.as_ref().is_some_and(|s| s.area_resume_pending) {
                                        span { class: "dashboard-empty-text", "Log resumed after a disconnect: engage an NPC to restore the area, boss encounters and timers" }
                                    } else {
                                        span { class: "dashboard-empty-text", "Incomplete log file: boss encounters and timers unavailable" }
                                    }
                                    SessionStatusChip { live_tailing, watching, prior: false, on_restart: restart_watcher, on_resume: resume_live }
                                }
                            }
                        }

                        if let Some(ref info) = session {
                            if has_player && !info.missing_area {
                            {
                            let is_historical = session_ended() || info.stale_session || !live_tailing;
                            rsx! {
                            div {
                                class: {
                                    let mut cls = String::from("session-dashboard-bar");
                                    if is_historical { cls.push_str(" historical"); }
                                    cls
                                },

                                // Character mismatch warning (corrupted log file)
                                if info.character_mismatch {
                                    div { class: "session-mismatch-warning",
                                        i { class: "fa-solid fa-triangle-exclamation" }
                                        " This log file contains multiple characters. Data may be inaccurate. Please relog to start a new session."
                                    }
                                }

                                // ── Always-visible header row (clickable to toggle collapse) ──
                                div {
                                    class: "dashboard-toggle-row",

                                    // Session tools on the left; character, duration and status on the right
                                    div { class: "dashboard-summary",
                                        AlacrityPill {
                                            player_name: session_info().and_then(|s| s.player_name),
                                            player_discipline: session_info().and_then(|s| s.player_discipline),
                                        }
                                        OpTimerControl { op_timer_secs, op_timer_running, live: live_tailing }
                                        if is_on("notes") {
                                            BossNotesMenu { area_bosses, selected_boss_id }
                                        }

                                        // Parsely upload (inline in summary)
                                        if !current_file.is_empty() {
                                            {
                                                let path = current_file.clone();
                                                let upload_result = upload_status().get(&path).cloned().or_else(|| {
                                                    log_files().iter().find(|f| f.path == path).and_then(|f| f.parsely.clone()).map(|link| (true, link))
                                                });
                                                rsx! {
                                                    div { class: "session-upload-group",
                                                        button {
                                                            class: "btn btn-session-upload",
                                                            title: "Upload session to Parsely",
                                                            onclick: {
                                                                let p = path.clone();
                                                                move |e| {
                                                                    e.stop_propagation();
                                                                    let filename = p.split('/').next_back()
                                                                        .or_else(|| p.split('\\').next_back())
                                                                        .unwrap_or("combat.txt")
                                                                        .to_string();
                                                                    parsely_upload.open_file(p.clone(), filename);
                                                                }
                                                            },
                                                            i { class: "fa-solid fa-cloud-arrow-up" }
                                                        }
                                                        if let Some((success, ref msg)) = upload_result {
                                                            if success {
                                                                button {
                                                                    class: "btn btn-session-upload-result",
                                                                    title: "Open in browser",
                                                                    onclick: {
                                                                        let url = msg.clone();
                                                                        move |e| {
                                                                            e.stop_propagation();
                                                                            let u = url.clone();
                                                                            spawn(async move { api::open_url(&u).await; });
                                                                        }
                                                                    },
                                                                    i { class: "fa-solid fa-external-link-alt" }
                                                                }
                                                            } else {
                                                                span { class: "upload-error", title: "{msg}",
                                                                    i { class: "fa-solid fa-triangle-exclamation" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }


                                        // Session facts on the right: who, how long, then live / prior
                                        span { class: "dashboard-identity",
                                            // Role icon (small)
                                            if let Some(ref role_name) = info.role_icon {
                                                if let Some(role_asset) = get_role_icon(role_name) {
                                                    img { class: "dashboard-role-icon", src: *role_asset }
                                                }
                                            }
                                            // Class icon (small)
                                            if let Some(ref icon_name) = info.class_icon {
                                                if let Some(icon_asset) = get_class_icon(icon_name) {
                                                    img { class: "dashboard-class-icon", src: *icon_asset }
                                                }
                                            }

                                            // Player name
                                            if let Some(ref name) = info.player_name {
                                                span { class: "dashboard-player-name", "{name}" }
                                            }

                                            // Duration badge
                                            if let Some(ref duration) = info.duration_formatted {
                                                span { class: "session-duration-badge",
                                                    title: session_time_text.as_deref().map(|t| format!("Session: {t}")).unwrap_or_default(),
                                                    i { class: "fa-regular fa-clock" }
                                                    " {duration}"
                                                }
                                            }
                                        }
                                        span { class: "header-controls-divider" }
                                        SessionStatusChip {
                                            live_tailing,
                                            watching,
                                            prior: session_ended() || info.stale_session,
                                            on_restart: restart_watcher,
                                            on_resume: resume_live,
                                        }
                                    }
                                }

                            }
                            }
                            }
                            }
                        }
                    }
                }

            } // end app-header

            // Tab Content
            div { class: "tab-content",
                // ─────────────────────────────────────────────────────────────
                // Overlays Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::Overlays {
                    section { class: "overlay-controls",
                        // Global controls as the header of the overlay card
                        div { class: "overlay-toolbar",
                            span { class: "overlay-toolbar-label", "Controls:" }
                            button {
                                class: if is_visible && any_enabled { "btn btn-control btn-visible" } else { "btn btn-control btn-hidden" },
                                title: if is_visible { "Hide all overlays" } else { "Show enabled overlays" },
                                disabled: !any_enabled,
                                onclick: move |_| {
                                    let mut toast = use_toast();
                                    spawn(async move {
                                        if api::toggle_visibility(is_visible).await {
                                            overlays_visible.set(!is_visible);
                                            if is_visible { move_mode.set(false); }
                                            if !is_visible && auto_hidden() {
                                                toast.show("Overlays are currently auto-hidden".to_string(), ToastSeverity::Info);
                                            }
                                        }
                                    });
                                },
                                if is_visible { i { class: "fa-solid fa-eye" } span { " Visible" } }
                                else { i { class: "fa-solid fa-eye-slash" } span { " Hidden" } }
                            }
                            button {
                                class: if is_move_mode { "btn btn-control btn-unlocked" } else { "btn btn-control btn-locked" },
                                title: if is_move_mode { "Lock overlays in place" } else { "Unlock overlays to move and resize them" },
                                disabled: !is_visible || !any_enabled || is_rearrange || (overlays_auto_hidden && !is_move_mode),
                                onclick: move |_| { let mut toast = use_toast(); spawn(async move {
                                    match api::toggle_move_mode().await {
                                        Ok(new_mode) => {
                                            move_mode.set(new_mode);
                                            if new_mode { rearrange_mode.set(false); }
                                        }
                                        Err(err) => toast.show(format!("Couldn't unlock overlays: {err}"), ToastSeverity::Normal),
                                    }
                                }); },
                                if is_move_mode { i { class: "fa-solid fa-lock-open" } span { " Unlocked" } }
                                else { i { class: "fa-solid fa-lock" } span { " Locked" } }
                            }
                            button {
                                class: if is_rearrange { "btn btn-control btn-rearrange btn-active" } else { "btn btn-control btn-rearrange" },
                                title: "Drag raid frames into a new order",
                                disabled: !is_visible || !raid_on || is_move_mode || overlays_auto_hidden,
                                onclick: move |_| { let mut toast = use_toast(); spawn(async move {
                                    match api::toggle_raid_rearrange().await {
                                        Ok(new_mode) => {
                                            rearrange_mode.set(new_mode);
                                        }
                                        Err(err) => toast.show(format!("Couldn't rearrange raid frames: {err}"), ToastSeverity::Normal),
                                    }
                                }); },
                                i { class: "fa-solid fa-grip" }
                                span { " Rearrange" }
                            }
                            if ocr_enabled() {
                                button {
                                    class: "btn btn-control",
                                    title: "Read player names off the game's raid frames (OCR)",
                                    disabled: !is_visible || !raid_on || overlays_auto_hidden,
                                    onclick: move |_| {
                                    let mut toast = use_toast();
                                    spawn(async move {
                                        if let Err(err) = api::detect_raid_names().await {
                                            toast.show(format!("Couldn't run name recognition: {err}"), ToastSeverity::Normal);
                                        }
                                    });
                                },
                                    i { class: "fa-solid fa-users-viewfinder" }
                                    span { " Detect Names" }
                                }
                            }
                            button {
                                class: "btn btn-control btn-clear-frames",
                                title: "Clear raid frame assignments",
                                disabled: !is_visible || !raid_on,
                                onclick: move |_| { spawn(async move { api::clear_raid_registry().await; }); },
                                i { class: "fa-solid fa-eraser" }
                                span { " Clear" }
                            }
                            if !any_enabled {
                                span { class: "overlay-toolbar-hint",
                                    i { class: "fa-solid fa-circle-info" }
                                    " Enable at least one overlay to toggle visibility and movement modes."
                                }
                            }
                        }

                        // Every install has a Default profile, so no overlay on is the new-install sign
                        if !any_enabled {
                            RecommendedSetup { overlays_enabled, move_mode }
                        }

                        // Overlay categories in columns
                        div { class: "overlay-categories",
                            for (category, defs) in OVERLAY_CATEGORIES {
                                div { class: "overlay-category",
                                    div { class: "category-header",
                                        h4 { class: "category-title", "{category}" }
                                        span { class: "category-count",
                                            "{defs.iter().filter(|d| is_on(d.key)).count()} of {defs.len()}"
                                        }
                                    }
                                    div { class: "category-buttons",
                                        for def in defs {
                                            {
                                                let (kind, key) = (def.kind, def.key);
                                                let on = is_on(key);
                                                rsx! {
                                                    OverlayToggle {
                                                        key: "{key}",
                                                        label: def.label,
                                                        icon: def.icon,
                                                        title: def.title,
                                                        active: on,
                                                        tab_key: def.has_settings.then_some(key),
                                                        on_toggle: move |_| { spawn(async move {
                                                            if api::toggle_overlay(kind, on).await {
                                                                set_overlay_enabled(&mut overlays_enabled, key, !on);
                                                                if on && key == "raid" { rearrange_mode.set(false); }
                                                            }
                                                        }); },
                                                        on_settings: open_overlay_settings,
                                                        drawer_overlay: drawer_overlay.clone(),
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "overlay-category",
                                div { class: "category-header",
                                    h4 { class: "category-title", "Metrics" }
                                    span { class: "category-count", "{metrics_on} of {metrics_total}" }
                                }
                                div { class: "category-buttons",
                                    for mt in MetricType::all().iter().filter(|mt| !MetricType::pvp().contains(mt)) {
                                        {
                                            let ot = *mt;
                                            let on = is_on(ot.config_key());
                                            rsx! {
                                                OverlayToggle {
                                                    key: "{ot.config_key()}",
                                                    label: ot.label(),
                                                    icon: ot.icon_class(),
                                                    title: ot.tooltip(),
                                                    active: on,
                                                    tab_key: ot.config_key(),
                                                    on_toggle: move |_| { spawn(async move {
                                                        if api::toggle_overlay(OverlayType::Metric(ot), on).await {
                                                            set_overlay_enabled(&mut overlays_enabled, ot.config_key(), !on);
                                                        }
                                                    }); },
                                                    on_settings: open_overlay_settings,
                                                    drawer_overlay: drawer_overlay.clone(),
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "overlay-category",
                                div { class: "category-header",
                                    h4 { class: "category-title", "PvP" }
                                    span { class: "category-count", "{pvp_on} of {pvp_total}" }
                                }
                                div { class: "category-buttons",
                                    OverlayToggle {
                                        label: "Enemy Frames",
                                        icon: "fa-solid fa-heart-pulse",
                                        title: "Enemy team HP frames with disciplines and targets",
                                        active: enemy_frames_on,
                                        tab_key: "enemy_frames",
                                        on_toggle: move |_| { spawn(async move {
                                            if api::toggle_overlay(OverlayType::EnemyFrames, enemy_frames_on).await {
                                                set_overlay_enabled(&mut overlays_enabled, "enemy_frames", !enemy_frames_on);
                                            }
                                        }); },
                                        on_settings: open_overlay_settings,
                                        drawer_overlay: drawer_overlay.clone(),
                                    }
                                    OverlayToggle {
                                        label: "PvP Scorecard",
                                        icon: "fa-solid fa-medal",
                                        title: "Your own scoreboard stats for the current or last match",
                                        active: pvp_scorecard_on,
                                        tab_key: "pvp_scorecard",
                                        on_toggle: move |_| { spawn(async move {
                                            if api::toggle_overlay(OverlayType::PvpScorecard, pvp_scorecard_on).await {
                                                set_overlay_enabled(&mut overlays_enabled, "pvp_scorecard", !pvp_scorecard_on);
                                            }
                                        }); },
                                        on_settings: open_overlay_settings,
                                        drawer_overlay: drawer_overlay.clone(),
                                    }
                                    for mt in MetricType::pvp() {
                                        {
                                            let ot = *mt;
                                            let on = is_on(ot.config_key());
                                            rsx! {
                                                OverlayToggle {
                                                    key: "{ot.config_key()}",
                                                    label: ot.label(),
                                                    icon: ot.icon_class(),
                                                    title: "DTPS by source over the past 20 seconds, with an optional total for the whole fight",
                                                    active: on,
                                                    tab_key: ot.config_key(),
                                                    on_toggle: move |_| { spawn(async move {
                                                        if api::toggle_overlay(OverlayType::Metric(ot), on).await {
                                                            set_overlay_enabled(&mut overlays_enabled, ot.config_key(), !on);
                                                        }
                                                    }); },
                                                    on_settings: open_overlay_settings,
                                                    drawer_overlay: drawer_overlay.clone(),
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                    }
                }

                // ─────────────────────────────────────────────────────────────
                // Encounter Editor Tab
                // ─────────────────────────────────────────────────────────────
                if kept(MainTab::EncounterBuilder) {
                    div { class: "kept-page", style: shown(MainTab::EncounterBuilder),
                        EncounterEditorPanel {
                            state: ui_state,
                        }
                    }
                }

                // ─────────────────────────────────────────────────────────────
                // Effects Tab
                // ─────────────────────────────────────────────────────────────
                if kept(MainTab::Effects) {
                    div { class: "kept-page", style: shown(MainTab::Effects),
                        EffectEditorPanel {
                            state: ui_state,
                            player_discipline: session_info().and_then(|s| s.player_discipline),
                        }
                    }
                }

                // ─────────────────────────────────────────────────────────────
                // Settings Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::Settings {
                    SettingsPage {
                        ui_state,
                        log_directory,
                        is_watching,
                        european_number_format,
                        ocr_enabled,
                        parsely_guilds,
                        parsely_selected_guild,
                    }
                }

                // ─────────────────────────────────────────────────────────────
                // History Tab
                // ─────────────────────────────────────────────────────────────
                if let Some(view) = active_tab().history_view() {
                    HistoryPanel {
                        european: *european_number_format.read(),
                        state: ui_state,
                        view,
                    }
                }

                // ─────────────────────────────────────────────────────────────
                // Characters Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::Characters {
                    CharactersPanel { state: ui_state }
                }

                // ─────────────────────────────────────────────────────────────
                // Data Explorer Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::DataExplorer {
                    ErrorBoundary {
                        handle_error: |_errors: ErrorContext| {
                            rsx! {
                                div { class: "error-boundary-fallback",
                                    style: "display: flex; flex-direction: column; align-items: center; justify-content: center; height: 100%; gap: 12px; color: var(--text-secondary, #999);",
                                    i { class: "fa-solid fa-triangle-exclamation", style: "font-size: 2rem;" }
                                    p { "Something went wrong." }
                                    button {
                                        class: "btn",
                                        onclick: move |_| {
                                            // Full page reload to recover from broken state
                                            if let Some(window) = web_sys::window() {
                                                let _ = window.location().reload();
                                            }
                                        },
                                        "Reload Page"
                                    }
                                }
                            }
                        },
                        DataExplorerPanel {
                            state: ui_state,
                            no_overlays: !any_enabled,
                        }
                    }
                }
            }

            // Overlay settings: docked beside the Overlays page whenever it is open
            if kept(MainTab::Overlays) {
                SettingsPanel {
                    parked: active_tab() != MainTab::Overlays,
                    settings: overlay_settings,
                    selected_tab: selected_overlay_tab,
                    profile_names: profile_names,
                    active_profile: active_profile,
                    overlays_enabled,
                    overlays_visible: overlays_visible,
                    move_mode,
                    section: settings_section,
                    on_settings_saved: move |_| {},
                    on_return: move |_| ui_state.write().active_tab = MainTab::Overlays,
                    profile_guard,
                    ui_state,
                }
            }

            // File browser modal
            if file_browser_open() {
                section { class: "drawer file-browser-drawer",

                    div { class: "file-browser-header",
                        div { class: "file-browser-header-top",
                            h3 {
                                i { class: "fa-solid fa-folder-open" }
                                " Log Files"
                            }
                            ToggleSwitch {
                                label: "Hide <1MB",
                                class: "file-browser-filter-toggle",
                                title: "Hide files smaller than 1MB",
                                checked: hide_small_log_files(),
                                on_change: move |checked: bool| {
                                    hide_small_log_files.set(checked);
                                    let mut toast = use_toast();
                                    spawn(async move {
                                        if let Err(err) = api::patch_config(|cfg| {
                                            cfg.hide_small_log_files = checked;
                                        }).await {
                                            toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                                        }
                                    });
                                },
                            }
                            button {
                                class: "btn btn-close",
                                title: "Close (Esc)",
                                "data-esc-close": true,
                                onclick: move |_| file_browser_open.set(false),
                                i { class: "fa-solid fa-xmark" }
                            }
                        }
                        div { class: "file-browser-search-wrap",
                            input {
                                class: "file-browser-search",
                                r#type: "text",
                                title: "Comma = AND. Besides names and dates: nim, hm, sm, fp, pvp, arena, warzone, dc",
                                placeholder: "Filter by name, date, day, area or tag (comma = AND, e.g. \"ToonName,Dxun\")...",
                                value: "{file_browser_filter}",
                                oninput: move |e| file_browser_filter.set(e.value()),
                            }
                            if !file_browser_filter().is_empty() {
                                button {
                                    class: "file-browser-search-clear",
                                    title: "Clear filter",
                                    onclick: move |_| file_browser_filter.set(String::new()),
                                    i { class: "fa-solid fa-xmark" }
                                }
                            }
                        }
                    }

                    div { id: FILE_LIST, class: "file-browser-list",
                        onscroll: move |_| {
                            let key = format!("{}|{}", file_browser_filter().to_lowercase(), hide_small_log_files());
                            file_paged.on_scroll(FILE_LIST, &key, log_files.read().len());
                        },
                        if !log_files_loaded() {
                            div { class: "file-browser-empty",
                                i { class: "fa-solid fa-spinner fa-spin" }
                                " Loading files..."
                            }
                        } else if log_files().is_empty() {
                            div { class: "file-browser-empty",
                                "Ensure "
                                span {
                                    class: "settings-link",
                                    onclick: move |_| { spawn(api::open_url(NO_DATA_HELP_URL)); },
                                    "combat logging is enabled"
                                }
                                " and "
                                span {
                                    class: "settings-link",
                                    onclick: move |_| {
                                        file_browser_open.set(false);
                                        ui_state.write().active_tab = MainTab::Settings;
                                    },
                                    "log directory is set"
                                }
                            }
                        } else {
                            {
                                let filter = file_browser_filter().to_lowercase();
                                let hide_small = hide_small_log_files();
                                let filtered: Vec<_> = log_files().iter().filter(|f| {
                                    // Size filter: hide files < 1MB if enabled
                                    if hide_small && f.file_size < 1024 * 1024 {
                                        return false;
                                    }
                                    // Text filter: comma-separated terms are ANDed
                                    // together (e.g. "X,Y" matches files with both X and Y).
                                    let terms: Vec<&str> = filter
                                        .split(',')
                                        .map(|t| t.trim())
                                        .filter(|t| !t.is_empty())
                                        .collect();
                                    if terms.is_empty() {
                                        return true;
                                    }
                                    let name = f.character_name.as_deref().unwrap_or("").to_lowercase();
                                    let date = f.date.to_lowercase();
                                    let day = f.day_of_week.to_lowercase();
                                    terms.iter().all(|term| {
                                        // Area names, plus the badge tier as a keyword
                                        // ("nim", "fp", "arena", ...; "pvp" covers both PvP tiers)
                                        let areas_match = f.areas.as_ref().is_some_and(|areas| {
                                            areas.iter().any(|a| {
                                                let tier = a.difficulty_tier.as_deref();
                                                a.display.to_lowercase().contains(term)
                                                    || a.area_name.to_lowercase().contains(term)
                                                    || tier == Some(*term)
                                                    || (*term == "pvp" && matches!(tier, Some("arena" | "warzone")))
                                            })
                                        });
                                        let dc_match = matches!(*term, "dc" | "d/c") && !f.link.tags().is_empty();
                                        name.contains(term) || date.contains(term) || day.contains(term) || areas_match || dc_match
                                    })
                                }).cloned().collect();
                                let shown = file_paged.limit(&format!("{filter}|{hide_small}"));
                                rsx! {
                                    if filtered.is_empty() {
                                        div { class: "file-browser-empty",
                                            if filter.trim().is_empty() {
                                                "Every log is under 1MB: turn off \"Hide <1MB\" to see them"
                                            } else {
                                                "No logs match this filter"
                                            }
                                        }
                                    }
                                    for file in filtered.iter().take(shown) {
                                {
                                    let path = file.path.clone();
                                    let path_for_upload = file.path.clone();
                                    let char_name = file.character_name.clone().unwrap_or_else(|| "Unknown".to_string());
                                    let date = file.date.clone();
                                    let day_of_week = file.day_of_week.clone();
                                    let size_str = if file.file_size >= 1024 * 1024 {
                                        format!("{:.1}mb", file.file_size as f64 / (1024.0 * 1024.0))
                                    } else {
                                        format!("{}kb", file.file_size / 1024)
                                    };
                                    let is_empty = file.is_empty;
                                    let is_current = path == current_file;
                                    let upload_result = upload_status().get(&path).cloned()
                                        .or_else(|| file.parsely.clone().map(|link| (true, link)));
                                    rsx! {
                                        div {
                                            class: match (is_empty, is_current) {
                                                (true, true) => "file-item empty current",
                                                (true, false) => "file-item empty",
                                                (false, true) => "file-item current",
                                                (false, false) => "file-item",
                                            },
                                            div { class: "file-info",
                                                span { class: "file-date",
                                                    "{date}"
                                                    if !day_of_week.is_empty() {
                                                        span { class: "file-day", " - {day_of_week}" }
                                                    }
                                                }
                                                div { class: "file-meta",
                                                    span { class: "file-char", "{char_name}" }
                                                    span { class: "file-sep", " • " }
                                                    span { class: "file-size", "{size_str}" }
                                                    for (label, tip) in file.link.tags() {
                                                        span { class: "file-dc", title: "{tip}", "{label}" }
                                                    }
                                                }
                                                // Show areas/operations visited in this file
                                                // Only instances and PvP maps, not open world
                                                {
                                                    // Helper to get difficulty CSS class; prefers the
                                                    // ID-derived tier (language-independent), falls back
                                                    // to English string matching for unknown IDs
                                                    fn difficulty_class(area: &AreaVisitInfo) -> &'static str {
                                                        match area.difficulty_tier.as_deref() {
                                                            Some("arena" | "warzone") => return "area-tag diff-pvp",
                                                            Some("fp") => return "area-tag diff-fp",
                                                            Some("nim") => return "area-tag diff-nim",
                                                            Some("hm") => return "area-tag diff-hm",
                                                            Some("sm") => return "area-tag diff-sm",
                                                            _ => {}
                                                        }
                                                        let lower = area.difficulty.to_lowercase();
                                                        // 4-player content (flashpoints) gets blue
                                                        if lower.contains("4 player") {
                                                            "area-tag diff-fp"
                                                        // 8/16 player operations get colored by difficulty
                                                        } else if lower.contains("master") {
                                                            "area-tag diff-nim"
                                                        } else if lower.contains("veteran") {
                                                            "area-tag diff-hm"
                                                        } else if lower.contains("story") {
                                                            "area-tag diff-sm"
                                                        } else {
                                                            "area-tag"
                                                        }
                                                    }

                                                    let instanced_areas: Vec<_> = file.areas.as_ref()
                                                        .map(|areas| areas.iter().filter(|a| !a.difficulty.is_empty() || a.difficulty_tier.is_some()).collect())
                                                        .unwrap_or_default();
                                                    let area_count = instanced_areas.len();
                                                    rsx! {
                                                        if !instanced_areas.is_empty() {
                                                            details { class: "file-areas",
                                                                summary {
                                                                    // Show first 3 badges in summary
                                                                    for area in instanced_areas.iter().take(3) {
                                                                        span { class: "{difficulty_class(area)}", "{area.display}" }
                                                                    }
                                                                    // Show "+N more" if there are more than 3
                                                                    if area_count > 3 {
                                                                        span { class: "area-tag area-more", "+{area_count - 3} more" }
                                                                    }
                                                                }
                                                                // When expanded, show all areas
                                                                if area_count > 3 {
                                                                    ul { class: "area-list",
                                                                        for area in instanced_areas.iter() {
                                                                            li { class: "{difficulty_class(area)}", "{area.display}" }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                // Failed upload this run; a link gets its own button
                                                if let Some((false, ref msg)) = upload_result {
                                                    span { class: "upload-status error", "{msg}" }
                                                }
                                            }
                                            div { class: "file-actions",
                                                button {
                                                    class: "btn btn-open",
                                                    disabled: is_empty || opener.busy(),
                                                    onclick: move |_| {
                                                        file_browser_open.set(false);
                                                        opener.open(path.clone(), None);
                                                    },
                                                    i { class: "fa-solid fa-eye" }
                                                    " Open"
                                                }
                                                button {
                                                    class: "btn btn-upload",
                                                    disabled: is_empty,
                                                    title: "Upload to Parsely.io",
                                                    onclick: {
                                                        let p = path_for_upload.clone();
                                                        let display_name = format!("{} - {}", char_name, date);
                                                        move |_| {
                                                            parsely_upload.open_file(p.clone(), display_name.clone());
                                                        }
                                                    },
                                                    i { class: "fa-solid fa-cloud-arrow-up" }
                                                }
                                                if let Some((true, url)) = upload_result.clone() {
                                                    button {
                                                        class: "btn btn-upload",
                                                        title: "Open on Parsely: {url}",
                                                        onclick: move |_| {
                                                            let u = url.clone();
                                                            spawn(async move { api::open_url(&u).await });
                                                        },
                                                        i { class: "fa-solid fa-up-right-from-square" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Changelog modal (What's New)
            if changelog_open() {
                div {
                    class: "modal-backdrop",
                    onclick: move |_| {
                        spawn(async move {
                            api::mark_changelog_viewed().await;
                            changelog_open.set(false);
                        });
                    },
                    div {
                        class: "changelog-modal",
                        onclick: move |e| e.stop_propagation(),
                        div { class: "changelog-header",
                            h3 {
                                i { class: "fa-solid fa-sparkles" }
                                " What's New"
                            }
                            button {
                                class: "btn btn-close",
                                onclick: move |_| {
                                    spawn(async move {
                                        api::mark_changelog_viewed().await;
                                        changelog_open.set(false);
                                    });
                                },
                                title: "Close",
                                i { class: "fa-solid fa-xmark" }
                            }
                        }
                        div {
                            class: "changelog-content",
                            dangerous_inner_html: "{changelog_html}"
                        }
                        div { class: "changelog-footer",
                            button {
                                class: "btn btn-primary",
                                onclick: move |_| {
                                    spawn(async move {
                                        api::mark_changelog_viewed().await;
                                        changelog_open.set(false);
                                    });
                                },
                                "Got it!"
                            }
                        }
                    }
                }
            }

            if screen_capture_permission_open() {
                div {
                    class: "modal-backdrop",
                    div {
                        class: "changelog-modal screen-capture-modal",
                        onclick: move |e| e.stop_propagation(),
                        div { class: "changelog-header screen-capture-header",
                            h3 {
                                i { class: "fa-solid fa-display" }
                                " Screen Capture Permission"
                            }
                            button {
                                class: "btn btn-close",
                                disabled: screen_capture_starting(),
                                onclick: move |_| screen_capture_permission_open.set(false),
                                title: "Close",
                                i { class: "fa-solid fa-xmark" }
                            }
                        }
                        div { class: "screen-capture-content",
                            p { "BARAS needs access to your screen to detect raid-frame names." }
                            p {
                                "Your desktop doesn't support BARAS's direct capture method. You will be asked to choose the monitor where SWTOR is running."
                            }
                            div { class: "screen-capture-note",
                                i { class: "fa-solid fa-shield-halved" }
                                div {
                                    strong { "What BARAS captures" }
                                    span { "Only the configured raid-frame area is processed for OCR. Debug captures are saved only when OCR debug dumps are enabled." }
                                }
                            }
                            if let Some(error) = screen_capture_error() {
                                div { class: "screen-capture-error", "{error}" }
                            }
                        }
                        div { class: "screen-capture-footer",
                            button {
                                class: "btn btn-secondary",
                                disabled: screen_capture_starting(),
                                onclick: move |_| screen_capture_permission_open.set(false),
                                "Not Now"
                            }
                            button {
                                class: "btn btn-primary",
                                disabled: screen_capture_starting(),
                                onclick: move |_| {
                                    screen_capture_starting.set(true);
                                    screen_capture_error.set(None);
                                    spawn(async move {
                                        match api::enable_screen_capture().await {
                                            Ok(()) => screen_capture_permission_open.set(false),
                                            Err(error) if error.to_lowercase().contains("declined") => {
                                                screen_capture_permission_open.set(false);
                                            }
                                            Err(error) => screen_capture_error.set(Some(error)),
                                        }
                                        screen_capture_starting.set(false);
                                    });
                                },
                                i { class: "fa-solid fa-display" }
                                if screen_capture_starting() { " Waiting..." } else { " Choose Monitor" }
                            }
                        }
                    }
                }
            }

            // Contributors modal
            ContributorsModal { open: contributors_open }

            // Once, after custom timer edits moved into preferences
            crate::components::TimerPrefsNoticeModal {
                on_show_pinned: move |_| {
                    *crate::components::editor_common::ENCOUNTER_ORIGIN.write() =
                        Some(crate::components::editor_common::Origin::Modified);
                    ui_state.write().active_tab = MainTab::EncounterBuilder;
                },
            }

            // Parsely upload modal
            ParselyUploadModal {
                guilds: parsely_guilds.read().clone(),
                selected_guild: parsely_selected_guild,
            }

            crate::components::compare::CompareHost { european: *european_number_format.read() }

            // Toast notifications (rendered on top of everything)
            FileOpenBanner {}
            if !changelog_open() {
                TipCard { ui_state, settings_section }
            }
            ToastFrame {}
        }
    }
}
