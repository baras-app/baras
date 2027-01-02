#![allow(non_snake_case)]

use baras_types::events;
use dioxus::prelude::*;
use std::collections::HashSet;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::api;
use crate::components::modal::Modal;
use crate::components::{
    CharactersPanel, ContributorsModal, DataExplorerPanel, EffectEditorPanel, EncounterEditorPanel, FileOpenBanner,
    HistoryPanel, NavMenu, OverlayStatusSignals, ParselyUploadModal, ProfileSync, SettingsPanel, SettingsSection,
    TipCard, ToastFrame, ToastSeverity, use_file_opener_provider, use_parsely_upload_provider,
    use_profile_switch_guard, use_toast_provider,
};
use crate::types::{MainTab, OverlaySettings, OverlayStepPatch, UiSessionState};

mod file_browser;
pub(crate) mod helpers;
mod overlay_controls;
mod recommended_setup;
mod session_bar;
mod settings;

use crate::state::{
    HistoryStateStoreExt, UiSessionStateStoreExt, use_backend_events, use_config_provider, use_session_provider,
};
use file_browser::FileBrowser;
use overlay_controls::OverlaysTab;
use session_bar::StatusRow;
use settings::SettingsPage;

const NO_DATA_HELP_URL: &str = "https://baras-app.github.io/#no-data";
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
static EFFECTS_CSS: Asset = asset!("/assets/effects.css");
static THEMES_DIR: Asset = asset!("/assets/themes", AssetOptions::folder());
/// Font Awesome 6.5.1 Free, shipped as a folder so its CSS finds `../webfonts/`
static FONT_AWESOME: Asset = asset!("/assets/fontawesome", AssetOptions::folder());
static LOGO: Asset = asset!("/assets/logo.png");
static LOGO_SANTA: Asset = asset!("/assets/logo-santa.png");
static FONT: Asset = asset!("/assets/StarJedi.ttf");

/// Wears a Santa hat through December (local time)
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
    use_hook(crate::install_panic_hook);
    let toast = use_toast_provider();
    use_parsely_upload_provider();

    let overlay_status = OverlayStatusSignals {
        enabled: use_signal(HashSet::new),
        visible: use_signal(|| true),
        move_mode: use_signal(|| false),
        rearrange_mode: use_signal(|| false),
        auto_hidden: use_signal(|| false),
        raid_auto_hidden: use_signal(|| false),
        offscreen: use_signal(Vec::new),
    };
    let profile_guard = use_profile_switch_guard();

    // A non-Live game environment is named in the header, so its logs never pass for Live
    let game_env = use_resource(|| async { api::get_game_environments().await.active });
    let sess = use_session_provider();
    let config = use_config_provider();
    let ui_state = use_store(UiSessionState::default);
    let opener = use_file_opener_provider(ui_state);
    use_backend_events(sess, config, overlay_status, ui_state, opener);

    let mut file_browser_open = use_signal(|| false);

    let theme = crate::theme::use_theme();
    let display = crate::display::use_display();
    crate::shortcuts::use_app_shortcuts(ui_state, theme);
    // Render reads only this, so explorer filter and sort writes to `ui_state` don't re-render App
    let active_tab = use_memo(move || *ui_state.active_tab().read());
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

    let mut overlay_settings = use_signal(OverlaySettings::default);
    let selected_overlay_tab = use_signal(|| crate::components::ALL_OVERLAYS_KEY.to_string());
    let settings_section = use_signal(|| SettingsSection::Overlays);
    crate::components::compare::use_compare_provider();
    let mut pending_steps = use_context_provider(|| Signal::new(Vec::<OverlayStepPatch>::new()));
    // The backend already saved a move-mode step change
    api::use_tauri_payload(events::OVERLAY_STEP, move |patch: OverlayStepPatch| {
        let _ = pending_steps.try_write().map(|mut w| w.push(patch.clone()));
        let _ = overlay_settings.try_write().map(|mut w| patch.apply(&mut w));
    });
    let mut app_version = use_signal(String::new);

    let mut update_installing = use_signal(|| false);

    let mut changelog_open = use_signal(|| false);
    let close_changelog = move || {
        spawn(async move {
            api::mark_changelog_viewed().await;
            changelog_open.set(false);
        });
    };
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

    let mut profile_names = use_signal(Vec::<String>::new);
    let mut active_profile = use_signal(|| None::<String>);
    let profile_sync = use_context_provider(|| ProfileSync {
        settings: overlay_settings,
        profile_names,
        active_profile,
        status: overlay_status,
    });

    // ─────────────────────────────────────────────────────────────────────────
    // Initial Load
    // ─────────────────────────────────────────────────────────────────────────

    use_future(move || async move {
        if let Some(config) = config.load().await {
            overlay_settings.set(config.overlay_settings);
            profile_names.set(config.profiles.iter().map(|p| p.name.clone()).collect());
            active_profile.set(config.active_profile_name);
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
            // Through the lens: a whole-store write would rerun every mounted Data Explorer loader
            let mut filter = ui_state.history().filter();
            let mut filter = filter.write();
            filter.flashpoints = config.raid_summaries_include_flashpoints;
            filter.min_pull_secs = config.history_min_pull_secs;
            filter.live_patch = config.history_live_patch;
        }

        app_version.set(api::get_app_version().await);
    });

    api::use_tauri_event(events::SCREEN_CAPTURE_PERMISSION_REQUIRED, move |_event: JsValue| {
        let _ = screen_capture_error.try_write().map(|mut value| *value = None);
        let _ = screen_capture_permission_open
            .try_write()
            .map(|mut value| *value = true);
    });

    // Listen for profile auto-switch events (profile match conditions). The backend has
    // already switched and reloaded the overlays, so unsaved style edits can't be kept
    let mut profile_switch_toast = toast;
    api::use_tauri_event(events::PROFILE_AUTO_SWITCHED, move |_event: JsValue| {
        if profile_guard.is_dirty() {
            profile_switch_toast.show(
                "Profile switched automatically; unsaved style changes were dropped",
                ToastSeverity::Info,
            );
        }
        spawn_local(profile_sync.reload());
    });

    let mut update_failed_toast = toast;
    api::use_tauri_event(events::UPDATE_FAILED, move |event: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
            && let Some(msg) = payload.as_string()
        {
            update_failed_toast.show(format!("Update failed: {}", msg), ToastSeverity::Critical);
        }
        let _ = update_installing.try_write().map(|mut w| *w = false);
    });

    let mut hotkeys_toast = toast;
    api::use_tauri_event(events::HOTKEYS_UNAVAILABLE, move |event: JsValue| {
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

    let mut auto_hidden_toast = toast;
    api::use_tauri_event(events::OVERLAYS_AUTO_HIDDEN, move |_event: JsValue| {
        auto_hidden_toast.show("Overlays are currently auto-hidden", ToastSeverity::Info);
    });

    let mut tray_toast = toast;
    api::use_tauri_event(events::TRAY_TOAST, move |event: JsValue| {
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

    let mut failed_hotkeys_toast = toast;
    use_future(move || async move {
        let failed = api::get_failed_hotkeys().await;
        if failed.is_empty() {
            return;
        }
        let list: Vec<String> = failed
            .iter()
            .map(|(action, key)| format!("{action} ({})", crate::shortcuts::hotkey_label(key)))
            .collect();
        failed_hotkeys_toast.show(
            format!(
                "Failed to register global hotkeys: {}. Another app may be using them. Pick others in Settings.",
                list.join(", ")
            ),
            ToastSeverity::Normal,
        );
    });

    let mut files_toast = toast;
    use_future(move || async move {
        for message in api::get_unreadable_files().await {
            files_toast.show(message, ToastSeverity::Critical);
        }
    });

    use_future(move || async move {
        let Some(response) = api::get_changelog(false).await else {
            return;
        };
        if response.first_run {
            // A new install has no use for release notes: start it at Basic Setup
            api::mark_changelog_viewed().await;
            ui_state.active_tab().set(MainTab::Overlays);
        } else if response.should_show
            && let Some(html) = response.html
        {
            changelog_html.set(html);
            changelog_open.set(true);
        }
    });

    let any_enabled = use_memo(move || overlay_status.any_enabled());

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
        link { rel: "stylesheet", href: EFFECTS_CSS }
        // Themes after the components: a theme's component overrides win ties
        for t in crate::theme::THEMES {
            link { key: "{t.id}", rel: "stylesheet", href: "{THEMES_DIR}/{t.id}.css" }
        }
        link { rel: "stylesheet", href: "{THEMES_DIR}/factions.css" }
        link { rel: "stylesheet", href: "{THEMES_DIR}/color-vision.css" }
        link { rel: "stylesheet", href: "{FONT_AWESOME}/css/all.min.css" }
        style { "@font-face {{ font-family: 'StarJedi'; src: url('{FONT}') format('truetype'); font-display: block; font-weight: normal; font-style: normal; }}" }

        main { class: "container",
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
                    div { class: "header-nav",
                        div { class: "header-tabs",
                            button {
                                class: if active_tab() == MainTab::DataExplorer { "tab-btn active" } else { "tab-btn" },
                                title: "Pull breakdowns for currently selected file",
                                onclick: move |_| ui_state.active_tab().set(MainTab::DataExplorer),
                                i { class: "fa-solid fa-magnifying-glass-chart" }
                                span { class: "tab-label", " Analysis" }
                            }
                            button {
                                class: if active_tab() == MainTab::Overlays { "tab-btn active" } else { "tab-btn" },
                                title: "Enable, arrange and customize overlays",
                                onclick: move |_| ui_state.active_tab().set(MainTab::Overlays),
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
                                    onclick: move |_| ui_state.active_tab().set(tab),
                                    i { class: icon }
                                    span { class: "tab-label", " {label}" }
                                }
                            }
                            // One tab for the four statistics views: the page itself
                            // carries the switch between them, and this reopens the last one
                            button {
                                class: if STATS_TABS.contains(&active_tab()) { "tab-btn active" } else { "tab-btn" },
                                title: "Boss statistics, raid summaries, PvP and dummy parses",
                                onclick: move |_| ui_state.active_tab().set(last_stats()),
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
                                    onclick: move |_| ui_state.active_tab().set(tab),
                                    i { class: icon }
                                    span { class: "tab-label", " {label}" }
                                }
                            }
                        }
                    }
                    div { class: "header-meta",
                        div { class: "header-version-group",
                            // Only an available update earns header space; the version and
                            // changelog live in the More menu
                            if let Some(ref update) = (sess.update)() {
                                button {
                                    class: if update_installing() { "header-version update-available updating" } else { "header-version update-available" },
                                    title: update.notes.as_deref().unwrap_or("Update available"),
                                    disabled: update_installing(),
                                    onclick: move |_| {
                                        update_installing.set(true);
                                        let mut toast = toast;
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
                                    if file_browser_open() {
                                        file_browser_open.set(false);
                                        return;
                                    }
                                    file_browser_open.set(true);
                                    spawn(async move {
                                        api::refresh_file_sizes().await;
                                        sess.reload_log_files().await;
                                    });
                                },
                                i { class: "fa-solid fa-folder-open" }
                            }
                            button {
                                class: if active_tab() == MainTab::Settings { "header-files-btn active" } else { "header-files-btn" },
                                title: "Settings: log directory, hotkeys, audio and application options",
                                onclick: move |_| ui_state.active_tab().set(MainTab::Settings),
                                i { class: "fa-solid fa-gear" }
                            }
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

                StatusRow { ui_state, profile_guard }

            }

            div { class: "tab-content",
                // ─────────────────────────────────────────────────────────────
                // Overlays Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::Overlays {
                    OverlaysTab { selected_overlay: selected_overlay_tab, section: settings_section }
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
                            player_discipline: (sess.info)().and_then(|s| s.player_discipline),
                        }
                    }
                }

                // ─────────────────────────────────────────────────────────────
                // Settings Tab
                // ─────────────────────────────────────────────────────────────
                if active_tab() == MainTab::Settings {
                    SettingsPage { ui_state }
                }

                // ─────────────────────────────────────────────────────────────
                // History Tab
                // ─────────────────────────────────────────────────────────────
                if let Some(view) = active_tab().history_view() {
                    HistoryPanel {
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
                                div { class: "empty-state",
                                    div { class: "empty-state-icon", i { class: "fa-solid fa-triangle-exclamation" } }
                                    p { "Something went wrong." }
                                    button {
                                        class: "btn",
                                        onclick: move |_| {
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
                            no_overlays: !any_enabled(),
                        }
                    }
                }
            }

            if kept(MainTab::Overlays) {
                SettingsPanel {
                    parked: active_tab() != MainTab::Overlays,
                    settings: overlay_settings,
                    selected_tab: selected_overlay_tab,
                    active_profile: active_profile,
                    overlays_enabled: overlay_status.enabled,
                    move_mode: overlay_status.move_mode,
                    section: settings_section,
                    on_settings_saved: move |_| {},
                    on_return: move |_| ui_state.active_tab().set(MainTab::Overlays),
                    profile_guard,
                    ui_state,
                }
            }

            FileBrowser { open: file_browser_open, ui_state }

            if changelog_open() {
                Modal {
                    title: "What's New",
                    icon: "fa-sparkles",
                    sheet: true,
                    class: "whats-new",
                    close_button: true,
                    on_close: move |_| close_changelog(),
                    footer: rsx! {
                        button { class: "btn btn-primary", onclick: move |_| close_changelog(), "Close" }
                    },
                    div { dangerous_inner_html: "{changelog_html}" }
                }
            }

            if screen_capture_permission_open() {
                Modal {
                    title: "Screen Capture Permission",
                    icon: "fa-display",
                    sheet: true,
                    class: "screen-capture-modal",
                    sticky: true,
                    close_button: true,
                    on_close: move |_| {
                        if !screen_capture_starting() {
                            screen_capture_permission_open.set(false);
                        }
                    },
                    footer: rsx! {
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
                    },
                        p { "BARAS needs access to your screen to detect raid-frame names." }
                        p {
                            "Your desktop can't use BARAS's direct screen capture. You will pick the monitor SWTOR runs on instead."
                        }
                        div { class: "screen-capture-note",
                            i { class: "fa-solid fa-shield-halved" }
                            div {
                                strong { "What BARAS captures" }
                                span { "BARAS only captures the area directly underneath the raid frame overlay. Images are only retained if debug capture is turned on." }
                            }
                        }
                        if let Some(error) = screen_capture_error() {
                            div { class: "screen-capture-error", "{error}" }
                        }
                }
            }

            ContributorsModal { open: contributors_open }

            // Once, after custom timer edits moved into preferences
            crate::components::TimerPrefsNoticeModal {
                on_show_pinned: move |_| {
                    *crate::components::editor_common::ENCOUNTER_ORIGIN.write() =
                        Some(crate::components::editor_common::Origin::Modified);
                    ui_state.active_tab().set(MainTab::EncounterBuilder);
                },
            }

            ParselyUploadModal {}

            crate::components::compare::CompareHost { }

            FileOpenBanner {}
            if !changelog_open() {
                TipCard { ui_state, settings_section, selected_overlay_tab }
            }
            ToastFrame {}
        }
    }
}
