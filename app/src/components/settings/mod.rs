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
mod profile_sync;
mod profiles;
mod pvp_scorecard;
mod raid;
mod reset;
mod timers;
mod widgets;

use dioxus::prelude::*;

use crate::api;
use crate::components::modal::ConfirmDialog;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{OverlaySettings, OverlayType, Ui};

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
pub use profile_sync::{OverlayStatusSignals, ProfileSync};
use profiles::ProfilesSection;
use pvp_scorecard::PvpScorecardTab;
use raid::RaidTab;
use timers::{TimerGroup, TimersTab};
use widgets::{StyleNav, TabButton};

#[derive(Clone, Copy, PartialEq)]
pub enum SettingsSection {
    Overlays,
    Profiles,
    Contents,
    Behavior,
}

pub const ALL_OVERLAYS_KEY: &str = "global";
pub(super) const ALL_METRICS_KEY: &str = baras_types::METRIC_STYLE_KEY;

fn overlay_label(key: &str) -> &'static str {
    match key {
        ALL_OVERLAYS_KEY => "All Overlays",
        ALL_METRICS_KEY => "All Metrics",
        _ => OverlayType::from_config_key(key).map_or("Overlay", |kind| kind.label()),
    }
}

const ALL_OVERLAYS_LAYER: (&str, &str, &str) = (ALL_OVERLAYS_KEY, "fa-solid fa-globe", "All Overlays");
const ALL_METRICS_LAYER: (&str, &str, &str) = (ALL_METRICS_KEY, "fa-solid fa-chart-simple", "All Metrics");

/// Shared layers above a page, outermost first
fn layer_parents(key: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match OverlayType::from_config_key(key) {
        Some(OverlayType::Metric(_)) => &[ALL_OVERLAYS_LAYER, ALL_METRICS_LAYER],
        _ if key == ALL_OVERLAYS_KEY => &[],
        _ => &[ALL_OVERLAYS_LAYER],
    }
}

#[component]
pub fn SettingsPanel(
    settings: Signal<OverlaySettings>,
    selected_tab: Signal<String>,
    active_profile: Signal<Option<String>>,
    overlays_enabled: Signal<std::collections::HashSet<String>>,
    move_mode: Signal<bool>,
    /// Lifted so picking a row in the overlay list can switch to Overlays
    mut section: Signal<SettingsSection>,
    on_settings_saved: EventHandler<()>,
    /// Another tab is open: stay mounted but hidden
    #[props(default)]
    parked: bool,
    on_return: EventHandler<()>,
    profile_guard: ProfileSwitchGuard,
    ui_state: Ui,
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
    let one_overlay = showing_overlays && OverlayType::from_config_key(&tab).is_some();
    let overlay_groups = crate::overlay_catalog::categories();
    let (reset_key, style_key) = (tab.clone(), tab.clone());
    let reset_label = overlay_label(&tab);

    let save_to_backend = move || {
        let new_settings = draft.current();
        async move {
            let mut merged = None;
            let saved = api::patch_config(|config| {
                // The draft is the whole overlay settings; keep what saves on its own
                // (window moves, overlay toggles)
                let old = std::mem::replace(&mut config.overlay_settings, new_settings);
                let s = &mut config.overlay_settings;
                s.positions = old.positions;
                s.enabled = old.enabled;
                merged = Some(s.clone());
            })
            .await;
            if let Err(err) = saved {
                draft.set_status(format!("Failed to save: {err}"));
                return false;
            }
            api::refresh_overlay_settings().await;
            // The merged settings (draft appearance + backend positions/enabled), not the stale draft
            if let Some(merged) = merged {
                settings.set(merged);
            }
            draft.set_status("Settings saved!".to_string());
            on_settings_saved.call(());
            true
        }
    };

    let discard = move || {
        draft.replace(settings());
        spawn(async move {
            api::refresh_overlay_settings().await;
        });
    };
    let save_label = match active_profile() {
        Some(profile) => format!("Save to '{profile}'"),
        _ => "Save".to_string(),
    };
    let save_hint = match active_profile() {
        Some(profile) => format!("Saving writes them to '{profile}'."),
        None => String::new(),
    };

    let reset_position = rsx! {
        button {
            class: "btn btn-reset",
            title: "Move this overlay back to its default position (useful if it is off-screen)",
            onclick: move |_| {
                let key = reset_key.clone();
                async move {
                    if toast.ok(api::reset_overlay_position(&key).await, "Failed to reset position").is_some() {
                        toast.show(format!("{reset_label} position reset"), ToastSeverity::Success);
                    }
                }
            },
            i { class: "fa-solid fa-arrows-to-dot" }
            span { " Reset Position" }
        }
    };

    let footer_resets = one_overlay.then(|| {
        rsx! {
            span { class: "settings-footer-resets",
                button { class: "btn btn-reset", onclick: move |_| draft.edit(|s| reset::reset_style(s, &style_key)),
                    i { class: "fa-solid fa-rotate-left" }
                    span { " Reset Style" }
                }
                {reset_position}
            }
        }
    });

    let open_global = move |_| selected_tab.set(ALL_OVERLAYS_KEY.to_string());
    let tab_content = match section() {
        SettingsSection::Profiles => rsx! {
        ProfilesSection { profile_guard }
                },
        SettingsSection::Behavior => rsx! { BehaviorTab {} },
        SettingsSection::Contents => rsx! { ContentsTab { ui_state } },
        SettingsSection::Overlays => {
            use OverlayType as O;
            let tab_key = tab.clone();
            let (tab, on_open_global) = (selected_tab, open_global);
            match OverlayType::from_config_key(&tab_key) {
                Some(O::Metric(_)) => rsx! { MetricTab { draft, tab_key: tab_key.clone(), tab, on_open_global } },
                Some(O::BossHealth) => rsx! { BossHealthTab { draft, tab, on_open_global } },
                Some(O::TimersA) => rsx! { TimersTab { draft, group: TimerGroup::A, tab, on_open_global } },
                Some(O::TimersB) => rsx! { TimersTab { draft, group: TimerGroup::B, tab, on_open_global } },
                Some(O::TimersFocus) => rsx! { TimersTab { draft, group: TimerGroup::Focus, tab, on_open_global } },
                Some(O::EffectsA) => rsx! { EffectsTab { draft, group: EffectsGroup::A, tab, on_open_global } },
                Some(O::EffectsB) => rsx! { EffectsTab { draft, group: EffectsGroup::B, tab, on_open_global } },
                Some(O::EffectsC) => rsx! { EffectsTab { draft, group: EffectsGroup::C, tab, on_open_global } },
                Some(O::Cooldowns) => rsx! { CooldownsTab { draft, group: CooldownGroup::A, tab, on_open_global } },
                Some(O::CooldownsB) => rsx! { CooldownsTab { draft, group: CooldownGroup::B, tab, on_open_global } },
                Some(O::DotTracker) => rsx! { DotTrackerTab { draft, tab, on_open_global } },
                Some(O::Notes) => rsx! { NotesTab { draft, tab, on_open_global } },
                Some(O::CombatTime) => rsx! { CombatTimeTab { draft, tab, on_open_global } },
                Some(O::BossPriority) => rsx! { BossPriorityTab { draft, tab, on_open_global } },
                Some(O::AbilityCast) => rsx! { AbilityCastTab { draft, tab, on_open_global } },
                Some(O::OperationTimer) => rsx! { OperationTimerTab { draft, tab, on_open_global } },
                Some(O::Challenges) => rsx! { ChallengesTab { draft, tab, on_open_global } },
                Some(O::Alerts) => rsx! { AlertsTab { draft, tab, on_open_global } },
                Some(O::EnemyFrames) => rsx! { EnemyFramesTab { draft, tab, on_open_global } },
                Some(O::PvpScorecard) => rsx! { PvpScorecardTab { draft, tab, on_open_global } },
                Some(O::Raid) => rsx! { RaidTab { draft, tab, on_open_global } },
                Some(O::Personal) => rsx! { PersonalTab { draft, tab, on_open_global } },
                None if tab_key == ALL_METRICS_KEY => rsx! { MetricsGlobalSection { draft } },
                // All Overlays, and any key left from an older version
                None => rsx! {
                    GlobalTab {
                        draft,
                        on_open_overlay: move |kind: OverlayType| selected_tab.set(kind.config_key().to_string()),
                    }
                },
            }
        }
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
                                for kind in items.iter().map(|def| def.kind) {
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
                }
                // The layers the page's settings come from; each parent opens its page
                if tab != ALL_OVERLAYS_KEY {
                    nav { class: "overlay-layer-path",
                        for (key, icon, label) in layer_parents(&tab) {
                            button {
                                class: "link-btn",
                                title: "Open {label}",
                                onclick: move |_| selected_tab.set(key.to_string()),
                                i { class: icon }
                                " {label}"
                            }
                            i { class: "fa-solid fa-chevron-right overlay-layer-sep" }
                        }
                        span { class: "overlay-layer-current", {overlay_label(&tab)} }
                    }
                }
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
                        onclick: move |_| discard(),
                        "Discard"
                    }
                }
                if !draft.status().is_empty() {
                    span { class: "save-status", "{draft.status()}" }
                }
                {footer_resets}
            }
        }

        // A profile switch would replace the draft: settle it first. The switch
        // reloads the overlays itself, so Discard skips the refresh
        if profile_guard.is_pending() {
            ConfirmDialog {
                question: "Unsaved overlay changes",
                consequence: "Switching profiles replaces your unsaved overlay style edits. {save_hint}",
                confirm_label: "Discard",
                sticky: true,
                on_confirm: move |_| {
                    draft.replace(settings());
                    if let Some(switch) = profile_guard.take() { switch.call(()); }
                },
                on_cancel: move |_| { profile_guard.take(); },
                actions: rsx! {
                    button {
                        class: "btn btn-save btn-sm",
                        onclick: move |_| async move {
                            if save_to_backend().await && let Some(switch) = profile_guard.take() {
                                switch.call(());
                            }
                        },
                        "Save and Switch"
                    }
                },
                if !draft.status().is_empty() {
                    p { class: "save-status", "{draft.status()}" }
                }
            }
        } else if parked && draft.has_changes() {
            // Left the page mid-edit: settle the draft instead of leaving it
            // previewing out of sight. Outside the parked (hidden) section
            ConfirmDialog {
                question: "Unsaved overlay changes",
                consequence: "Your overlay style edits are previewing but have not been saved. {save_hint}",
                confirm_label: "Discard",
                cancel_label: "Keep Editing",
                sticky: true,
                on_confirm: move |_| discard(),
                on_cancel: move |_| on_return.call(()),
                actions: rsx! {
                    button { class: "btn btn-save btn-sm", onclick: move |_| async move { save_to_backend().await; }, "Save" }
                },
                if !draft.status().is_empty() {
                    p { class: "save-status", "{draft.status()}" }
                }
            }
        }
    }
}
