//! Overlay settings drawer: profiles, global options, and one tab per overlay.
//!
//! Slides in from the right so the overlay control panel stays usable beside
//! it; the gear on any overlay toggle opens it on that overlay.

mod ability_cast;
mod alerts;
mod boss_health;
mod boss_priority;
mod challenges;
mod combat_time;
mod contents;
mod cooldowns;
mod dot_tracker;
mod draft;
mod effects;
mod enemy_frames;
mod frame_style;
mod global;
mod metric;
mod metrics_global;
mod notes;
mod operation_timer;
mod page;
mod personal;
mod profile_auto_switch;
mod profiles;
mod pvp_scorecard;
mod raid;
mod reset;
mod timers;
mod widgets;

use dioxus::prelude::*;

use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{MetricType, OverlaySettings, OverlayType, UiSessionState};

use ability_cast::AbilityCastTab;
use alerts::AlertsTab;
use boss_health::BossHealthTab;
use boss_priority::BossPriorityTab;
use challenges::ChallengesTab;
use combat_time::CombatTimeTab;
use contents::{ContentsLine, ContentsTab};
use cooldowns::{CooldownGroup, CooldownsTab};
use dot_tracker::DotTrackerTab;
use draft::ProfileSwitchGuard;
pub use draft::use_profile_switch_guard;
use draft::use_settings_draft;
use effects::{EffectsGroup, EffectsTab};
use enemy_frames::EnemyFramesTab;
use global::{BehaviorTab, GlobalTab};
use metric::MetricTab;
use metrics_global::MetricsGlobalSection;
use notes::NotesTab;
use operation_timer::OperationTimerTab;
use personal::PersonalTab;
use profiles::ProfilesSection;
use pvp_scorecard::PvpScorecardTab;
use raid::RaidTab;
use timers::{TimerGroup, TimersTab};
use widgets::{ResetRow, StyleNav, TabButton};

/// Top-level drawer tabs
#[derive(Clone, Copy, PartialEq)]
pub enum SettingsSection {
    /// Style of the overlay picked in its selector, or of every overlay / every meter
    Overlays,
    Profiles,
    Contents,
    /// Hiding, frame rate and icon/timer effects for every overlay
    Behavior,
}

/// Selector entries above the overlays: the styles every overlay, or every meter, follows
pub const ALL_OVERLAYS_KEY: &str = "global";
pub(super) const ALL_METRICS_KEY: &str = baras_types::METRIC_STYLE_KEY;

/// Non-metric overlays as the selector groups them
const OVERLAY_GROUPS: &[(&str, &[OverlayType])] = &[
    (
        "General",
        &[
            OverlayType::Personal,
            OverlayType::Raid,
            OverlayType::Alerts,
            OverlayType::CombatTime,
            OverlayType::OperationTimer,
            OverlayType::AbilityCast,
        ],
    ),
    (
        "Encounters",
        &[
            OverlayType::BossHealth,
            OverlayType::TimersA,
            OverlayType::TimersB,
            OverlayType::Challenges,
            OverlayType::Notes,
            OverlayType::BossPriority,
        ],
    ),
    (
        "Effects",
        &[
            OverlayType::EffectsA,
            OverlayType::EffectsB,
            OverlayType::EffectsC,
            OverlayType::Cooldowns,
            OverlayType::CooldownsB,
            OverlayType::DotTracker,
        ],
    ),
    ("PvP", &[OverlayType::EnemyFrames, OverlayType::PvpScorecard]),
];

/// Every selectable overlay, with the metric overlays appended to their groups
fn overlay_groups() -> Vec<(&'static str, Vec<OverlayType>)> {
    let mut groups: Vec<_> = OVERLAY_GROUPS.iter().map(|(g, items)| (*g, items.to_vec())).collect();
    if let Some((_, pvp)) = groups.iter_mut().find(|(g, _)| *g == "PvP") {
        pvp.extend(MetricType::pvp().iter().copied().map(OverlayType::Metric));
    }
    let metrics = MetricType::all()
        .iter()
        .filter(|m| !MetricType::pvp().contains(m))
        .copied()
        .map(OverlayType::Metric)
        .collect();
    groups.push(("Metrics", metrics));
    groups
}

fn overlay_label(key: &str) -> &'static str {
    OverlayType::from_config_key(key).map_or("Overlay", |kind| kind.label())
}

#[component]
pub fn SettingsPanel(
    settings: Signal<OverlaySettings>,
    selected_tab: Signal<String>,
    profile_names: Signal<Vec<String>>,
    active_profile: Signal<Option<String>>,
    overlays_enabled: Signal<std::collections::HashSet<String>>,
    overlays_visible: Signal<bool>,
    /// Overlays are unlocked, so each shows sample data
    move_mode: Signal<bool>,
    /// Which top tab shows; lifted so a control-panel gear can switch to Overlays
    mut section: Signal<SettingsSection>,
    on_settings_saved: EventHandler<()>,
    /// Another tab is open: stay mounted but hidden
    #[props(default)]
    parked: bool,
    /// "Keep editing" on the leave prompt: back to the Overlays page
    on_return: EventHandler<()>,
    profile_guard: ProfileSwitchGuard,
    /// The Contents links switch to the Effects or Timers page
    ui_state: Signal<UiSessionState>,
) -> Element {
    let draft = use_settings_draft(settings);
    use_context_provider(|| StyleNav(selected_tab));
    use_effect(move || profile_guard.set_dirty(draft.has_changes()));
    // The panel outlives the Overlays page (parked while another tab is open), so
    // unsaved edits keep previewing; dropping it puts the overlays back to the saved settings
    use_drop(move || {
        profile_guard.set_dirty(false);
        if draft.abandon() {
            wasm_bindgen_futures::spawn_local(async {
                api::refresh_overlay_settings().await;
            });
        }
    });
    let mut toast = use_toast();

    let tab = selected_tab();
    let showing_overlays = section() == SettingsSection::Overlays;
    // One overlay picked, not one of the defaults
    let one_overlay = showing_overlays && OverlayType::from_config_key(&tab).is_some();
    let overlay_groups = overlay_groups();
    // Captured by the footer's reset button
    let (reset_key, style_key) = (tab.clone(), tab.clone());
    let reset_label = overlay_label(&tab);

    // Save settings to backend
    let save_to_backend = move || {
        let new_settings = draft.current();
        async move {
            if let Some(mut config) = api::get_config().await {
                // The draft is the whole overlay settings; keep what saves on its own
                // (window moves, overlay toggles, the instant Global checkboxes)
                let old = std::mem::replace(&mut config.overlay_settings, new_settings);
                let s = &mut config.overlay_settings;
                s.positions = old.positions;
                s.enabled = old.enabled;
                s.animations = old.animations;
                s.icon_wipe = old.icon_wipe;

                if let Err(err) = api::update_config(&config).await {
                    draft.set_status(format!("Failed to save: {}", err));
                    false
                } else {
                    api::refresh_overlay_settings().await;
                    // Use the merged config (draft appearance + backend positions/enabled)
                    // rather than the stale draft.
                    settings.set(config.overlay_settings.clone());
                    draft.set_status("Settings saved!".to_string());
                    on_settings_saved.call(());
                    true
                }
            } else {
                false
            }
        }
    };

    // Footer and leave prompt: drop the edits and put the overlays back as saved
    let discard = move |_| {
        draft.replace(settings());
        spawn(async move {
            api::refresh_overlay_settings().await;
        });
    };
    // Says where the changes go
    let save_label = match active_profile() {
        Some(profile) => format!("Save to '{profile}'"),
        _ => "Save".to_string(),
    };
    // The prompts' buttons stay short, so their text names the profile
    let save_hint = match active_profile() {
        Some(profile) => format!("Saving writes them to '{profile}'."),
        None => String::new(),
    };

    // Sits beside the style reset
    let reset_position = rsx! {
        button {
            class: "btn btn-reset",
            title: "Move this overlay back to its default position (useful if it is off-screen)",
            onclick: move |_| {
                let key = reset_key.clone();
                async move {
                    match api::reset_overlay_position(&key).await {
                        Ok(_) => {
                            toast.show(format!("{reset_label} position reset"), ToastSeverity::Success);
                        }
                        Err(err) => toast.show(format!("Failed to reset position: {err}"), ToastSeverity::Normal),
                    }
                }
            },
            i { class: "fa-solid fa-arrows-to-dot" }
            span { " Reset Position" }
        }
    };

    // One reset for the whole page, pinned above it
    let pinned_reset = one_overlay.then(|| {
        rsx! {
            ResetRow {
                on_reset: move |_| draft.edit(|s| reset::reset_style(s, &style_key)),
                actions: reset_position,
            }
        }
    });

    let open_global = move |_| selected_tab.set(ALL_OVERLAYS_KEY.to_string());
    let tab_content = match section() {
        SettingsSection::Profiles => rsx! {
            ProfilesSection {
                settings,
                profile_names,
                active_profile,
                overlays_enabled,
                overlays_visible,
                profile_guard,
            }
        },
        SettingsSection::Behavior => rsx! { BehaviorTab { draft } },
        SettingsSection::Contents => rsx! { ContentsTab { ui_state } },
        SettingsSection::Overlays => match tab.as_str() {
            ALL_OVERLAYS_KEY => rsx! {
                GlobalTab {
                    draft,
                    on_open_overlay: move |kind: OverlayType| selected_tab.set(kind.config_key().to_string()),
                }
            },
            ALL_METRICS_KEY => rsx! { MetricsGlobalSection { draft } },
            "boss_health" => rsx! { BossHealthTab { draft, tab: selected_tab, on_open_global: open_global } },
            "timers_a" => {
                rsx! { TimersTab { draft, group: TimerGroup::A, tab: selected_tab, on_open_global: open_global } }
            }
            "timers_b" => {
                rsx! { TimersTab { draft, group: TimerGroup::B, tab: selected_tab, on_open_global: open_global } }
            }
            "effects_a" => {
                rsx! { EffectsTab { draft, group: EffectsGroup::A, tab: selected_tab, on_open_global: open_global } }
            }
            "effects_b" => {
                rsx! { EffectsTab { draft, group: EffectsGroup::B, tab: selected_tab, on_open_global: open_global } }
            }
            "effects_c" => {
                rsx! { EffectsTab { draft, group: EffectsGroup::C, tab: selected_tab, on_open_global: open_global } }
            }
            "cooldowns" => {
                rsx! { CooldownsTab { draft, group: CooldownGroup::A, tab: selected_tab, on_open_global: open_global } }
            }
            "cooldowns_b" => {
                rsx! { CooldownsTab { draft, group: CooldownGroup::B, tab: selected_tab, on_open_global: open_global } }
            }
            "dot_tracker" => rsx! { DotTrackerTab { draft, tab: selected_tab, on_open_global: open_global } },
            "notes" => rsx! { NotesTab { draft, tab: selected_tab, on_open_global: open_global } },
            "combat_time" => rsx! { CombatTimeTab { draft, tab: selected_tab, on_open_global: open_global } },
            "boss_priority" => rsx! { BossPriorityTab { draft, tab: selected_tab, on_open_global: open_global } },
            "ability_cast" => rsx! { AbilityCastTab { draft, tab: selected_tab, on_open_global: open_global } },
            "operation_timer" => rsx! { OperationTimerTab { draft, tab: selected_tab, on_open_global: open_global } },
            "challenges" => rsx! { ChallengesTab { draft, tab: selected_tab, on_open_global: open_global } },
            "alerts" => rsx! { AlertsTab { draft, tab: selected_tab, on_open_global: open_global } },
            "enemy_frames" => rsx! { EnemyFramesTab { draft, tab: selected_tab, on_open_global: open_global } },
            "pvp_scorecard" => rsx! { PvpScorecardTab { draft, tab: selected_tab, on_open_global: open_global } },
            "raid" => rsx! { RaidTab { draft, tab: selected_tab, on_open_global: open_global } },
            "personal" => rsx! { PersonalTab { draft, tab: selected_tab, on_open_global: open_global } },
            _ => rsx! { MetricTab { draft, tab_key: tab.clone(), tab: selected_tab, on_open_global: open_global } },
        },
    };

    rsx! {
        // Parked: off-screen and out of the docked layout, with its draft intact
        section {
            class: if parked { "drawer settings-panel-parked" } else { "drawer settings-panel" },
            div { class: "settings-header",
                h3 { "Overlay Settings" }
                if draft.has_changes() {
                    span { class: "unsaved-indicator", title: "Style changes are previewing on the overlays but not saved yet" }
                }
            }

            // Outside the scrolling content, so the section and the overlay being
            // edited stay in view
            div { class: "settings-top-tabs",
                TabButton { label: "Style", icon: "fa-solid fa-palette", active: section() == SettingsSection::Overlays, onclick: move |_| section.set(SettingsSection::Overlays) }
                TabButton { label: "Profiles", icon: "fa-solid fa-user", active: section() == SettingsSection::Profiles, onclick: move |_| section.set(SettingsSection::Profiles) }
                TabButton { label: "Contents", icon: "fa-solid fa-file-lines", active: section() == SettingsSection::Contents, onclick: move |_| section.set(SettingsSection::Contents) }
                TabButton { label: "Behavior", icon: "fa-solid fa-sliders", active: section() == SettingsSection::Behavior, onclick: move |_| section.set(SettingsSection::Behavior) }
            }
            if showing_overlays {
                div { class: "setting-row overlay-select-row",
                    label { "Overlay" }
                    select {
                        value: "{tab}",
                        onchange: move |e: Event<FormData>| selected_tab.set(e.value()),
                        optgroup { label: "Defaults",
                            option { value: ALL_OVERLAYS_KEY, selected: tab == ALL_OVERLAYS_KEY, "All Overlays" }
                            option { value: ALL_METRICS_KEY, selected: tab == ALL_METRICS_KEY, "All Metrics" }
                        }
                        for (group, items) in overlay_groups.iter() {
                            optgroup { label: "{group}",
                                for kind in items.iter() {
                                    option {
                                        key: "{kind.config_key()}",
                                        value: kind.config_key(),
                                        selected: kind.config_key() == tab,
                                        {kind.label()}
                                    }
                                }
                            }
                        }
                    }
                    for (key, icon, title) in [
                        (ALL_OVERLAYS_KEY, "fa-solid fa-globe", "All Overlays"),
                        (ALL_METRICS_KEY, "fa-solid fa-chart-simple", "All Metrics"),
                    ] {
                        button {
                            class: if tab == key { "btn btn-ghost btn-sm active" } else { "btn btn-ghost btn-sm" },
                            title,
                            onclick: move |_| selected_tab.set(key.to_string()),
                            i { class: icon }
                        }
                    }
                }
                // Why edits may not be visible on the overlay right now
                if one_overlay && !overlays_enabled.read().contains(&tab) {
                    p { class: "hint",
                        i { class: "fa-solid fa-circle-info" }
                        " This overlay is off. Turn it on to preview changes."
                    }
                } else if one_overlay && !move_mode() {
                    p { class: "hint",
                        i { class: "fa-solid fa-circle-info" }
                        " Out of combat, unlock overlays to preview changes."
                    }
                }
            }

            div { class: "settings-content",
                if one_overlay {
                    ContentsLine { tab_key: tab.clone(), ui_state }
                }
                {pinned_reset}
                {tab_content}
            }

            // Style edits are the only thing left to save (toggles and moves save
            // themselves), so their unsaved state is called out here, on their page
            div { class: if draft.has_changes() { "settings-footer unsaved" } else { "settings-footer" },
                if draft.has_changes() {
                    span { class: "settings-footer-note",
                        i { class: "fa-solid fa-circle-exclamation" }
                        " Unsaved style changes"
                    }
                }
                button {
                    class: if draft.has_changes() { "btn btn-save btn-unsaved" } else { "btn btn-save" },
                    disabled: !draft.has_changes(),
                    onclick: move |_| async move { save_to_backend().await; },
                    // The highlight is the unsaved marker
                    "{save_label}"
                }
                if draft.has_changes() {
                    button {
                        class: "btn",
                        title: "Drop the unsaved style changes and put the overlays back as saved",
                        onclick: discard,
                        "Discard"
                    }
                }
                if !draft.status().is_empty() {
                    span { class: "save-status", "{draft.status()}" }
                }
            }
        }

        // A profile switch would replace the draft: settle it first. The switch
        // reloads the overlays itself, so Discard skips the refresh
        if profile_guard.is_pending() {
            div { class: "modal-overlay",
                div { class: "modal-content discard-prompt",
                    div { class: "modal-header", h3 { "Unsaved overlay changes" } }
                    p { "Switching profiles replaces your unsaved overlay style edits. {save_hint}" }
                    if !draft.status().is_empty() {
                        p { class: "save-status", "{draft.status()}" }
                    }
                    div { class: "modal-footer",
                        button { class: "btn btn-sm", onclick: move |_| { profile_guard.take(); }, "Cancel" }
                        button {
                            class: "btn btn-danger btn-sm",
                            onclick: move |_| {
                                draft.replace(settings());
                                if let Some(switch) = profile_guard.take() { switch.call(()); }
                            },
                            "Discard"
                        }
                        button {
                            class: "btn btn-save btn-sm",
                            onclick: move |_| async move {
                                if save_to_backend().await && let Some(switch) = profile_guard.take() {
                                    switch.call(());
                                }
                            },
                            "Save and Switch"
                        }
                    }
                }
            }
        } else if parked && draft.has_changes() {
            // Left the page mid-edit: settle the draft instead of leaving it
            // previewing out of sight. Outside the parked (hidden) section
            div { class: "modal-overlay",
                div { class: "modal-content discard-prompt",
                    div { class: "modal-header", h3 { "Unsaved overlay changes" } }
                    p { "Your overlay style edits are previewing but have not been saved. {save_hint}" }
                    if !draft.status().is_empty() {
                        p { class: "save-status", "{draft.status()}" }
                    }
                    div { class: "modal-footer",
                        button { class: "btn btn-sm", onclick: move |_| on_return.call(()), "Keep Editing" }
                        button { class: "btn btn-danger btn-sm", onclick: discard, "Discard" }
                        button { class: "btn btn-save btn-sm", onclick: move |_| async move { save_to_backend().await; }, "Save" }
                    }
                }
            }
        }
    }
}
