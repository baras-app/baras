use dioxus::prelude::*;

use super::helpers::{is_macos, set_overlay_enabled};
use super::recommended_setup::RecommendedSetup;
use crate::api;
use crate::components::{
    OverlayStatusSignals, OverlayToggle, ProfileSwitchGuard, ProfileSync, SettingsSection, ToastManager, ToastSeverity,
    use_toast,
};
use crate::overlay_catalog;
use crate::state::use_config;
use crate::types::OverlayType;

/// What the buttons in the header and those of the Overlays tab both do
#[derive(Clone, Copy)]
struct Actions {
    status: OverlayStatusSignals,
    toast: ToastManager,
}

fn use_actions() -> Actions {
    Actions {
        status: use_context::<ProfileSync>().status,
        toast: use_toast(),
    }
}

impl Actions {
    fn toggle_visibility(self) {
        let Self { mut status, mut toast } = self;
        let was_visible = *status.visible.peek();
        spawn(async move {
            if api::toggle_visibility(was_visible).await {
                status.visible.set(!was_visible);
                if was_visible {
                    status.move_mode.set(false);
                } else if (status.auto_hidden)() {
                    toast.show("Overlays are currently auto-hidden".to_string(), ToastSeverity::Info);
                }
            }
        });
    }

    fn toggle_move_mode(self) {
        let Self { mut status, toast } = self;
        spawn(async move {
            if let Some(on) = toast.ok(api::toggle_move_mode().await, "Couldn't unlock overlays") {
                status.move_mode.set(on);
                if on {
                    status.rearrange_mode.set(false);
                }
            }
        });
    }

    fn toggle_rearrange(self) {
        let Self { mut status, toast } = self;
        spawn(async move {
            if let Some(on) = toast.ok(api::toggle_raid_rearrange().await, "Couldn't rearrange raid frames") {
                status.rearrange_mode.set(on);
            }
        });
    }

    fn detect_names(self) {
        let mut toast = self.toast;
        spawn(async move {
            if let Err(err) = api::detect_raid_names().await {
                toast.show(format!("Couldn't run name recognition: {err}"), ToastSeverity::Normal);
            }
        });
    }

    fn clear_raid_frames(self) {
        spawn(async move {
            api::clear_raid_registry().await;
        });
    }
}

/// Never available on macOS
fn use_ocr_enabled() -> Memo<bool> {
    let config = use_config().value;
    use_memo(move || config.read().ocr_enabled && !is_macos())
}

/// On every tab
#[component]
pub(super) fn HeaderOverlayControls(profile_guard: ProfileSwitchGuard) -> Element {
    let actions = use_actions();
    let OverlayStatusSignals {
        enabled,
        visible,
        move_mode,
        rearrange_mode,
        auto_hidden,
        raid_auto_hidden,
        mut offscreen,
    } = actions.status;
    let toast = actions.toast;
    let ocr_enabled = use_ocr_enabled();
    let (is_visible, is_move_mode, is_rearrange) = (visible(), move_mode(), rearrange_mode());
    let any_enabled = actions.status.any_enabled();

    rsx! {
        div { class: "header-overlay-controls",
            button {
                class: if is_visible { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                title: if is_visible { "Hide overlays" } else { "Show overlays" },
                disabled: !any_enabled,
                onclick: move |_| actions.toggle_visibility(),
                i { class: if is_visible { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
            }
            if is_visible && !offscreen.read().is_empty() {
                button {
                    class: "offscreen-alert",
                    title: "Some overlays are off screen. Click to move them back to their default positions.",
                    onclick: move |_| {
                        spawn(async move {
                            if toast.ok(api::reset_offscreen_overlays().await, "Couldn't move overlays").is_some() {
                                offscreen.set(Vec::new());
                            }
                        });
                    },
                    i { class: "fa-solid fa-display" }
                    " Off screen"
                }
            }
            if auto_hidden() {
                span {
                    class: "auto-hide-indicator",
                    title: "Overlays auto-hidden",
                    i { class: "fa-solid fa-eye-slash" }
                    " Auto"
                }
            }
            button {
                class: if is_move_mode { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                title: if is_move_mode { "Lock overlays" } else { "Unlock overlays (move/resize)" },
                disabled: !is_visible || !any_enabled || is_rearrange,
                onclick: move |_| actions.toggle_move_mode(),
                i { class: if is_move_mode { "fa-solid fa-lock-open" } else { "fa-solid fa-lock" } }
            }
            if enabled.read().contains("raid") {
                span { class: "header-controls-divider" }
                button {
                    class: if is_rearrange { "btn btn-header-overlay active" } else { "btn btn-header-overlay" },
                    title: "Rearrange raid frames",
                    disabled: !is_visible || is_move_mode || raid_auto_hidden(),
                    onclick: move |_| actions.toggle_rearrange(),
                    i { class: "fa-solid fa-grip" }
                }
                if ocr_enabled() {
                    button {
                        class: "btn btn-header-overlay",
                        title: "Read player names off the game's raid frames (OCR)",
                        disabled: !is_visible || raid_auto_hidden(),
                        onclick: move |_| actions.detect_names(),
                        i { class: "fa-solid fa-users-viewfinder" }
                    }
                }
                button {
                    class: "btn btn-header-overlay",
                    title: "Clear raid frame assignments",
                    onclick: move |_| actions.clear_raid_frames(),
                    i { class: "fa-solid fa-eraser" }
                }
                span { class: "header-controls-divider" }
            }
            ProfileSelect { profile_guard }
        }
    }
}

#[component]
fn ProfileSelect(profile_guard: ProfileSwitchGuard) -> Element {
    let sync = use_context::<ProfileSync>();
    let ProfileSync {
        profile_names,
        mut active_profile,
        ..
    } = sync;
    let mut toast = use_toast();

    rsx! {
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
                    if selected.is_empty() {
                        return;
                    }
                    profile_guard.confirm(move |_| {
                        let selected = selected.clone();
                        let previous = active_profile();
                        active_profile.set(Some(selected.clone()));
                        spawn(async move {
                            if let Err(err) = api::load_profile(&selected).await {
                                active_profile.set(previous);
                                toast.show(format!("Failed to load profile: {}", err), ToastSeverity::Normal);
                            } else {
                                sync.reload().await;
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

#[component]
pub(super) fn OverlaysTab(mut selected_overlay: Signal<String>, mut section: Signal<SettingsSection>) -> Element {
    let actions = use_actions();
    let OverlayStatusSignals {
        mut enabled,
        visible,
        move_mode,
        mut rearrange_mode,
        raid_auto_hidden,
        ..
    } = actions.status;
    let ocr_enabled = use_ocr_enabled();
    let enabled_set = enabled();
    let is_on = |key: &str| enabled_set.contains(key);
    let (is_visible, is_move_mode, is_rearrange) = (visible(), move_mode(), rearrange_mode());
    let any_enabled = actions.status.any_enabled();
    let raid_on = is_on("raid");
    let open_settings = move |key: &'static str| {
        selected_overlay.set(key.to_string());
        section.set(SettingsSection::Overlays);
    };
    let drawer_overlay = if section() == SettingsSection::Overlays {
        selected_overlay()
    } else {
        String::new()
    };

    rsx! {
        section { class: "overlay-controls",
            div { class: "overlay-toolbar",
                span { class: "overlay-toolbar-label", "Controls:" }
                button {
                    class: if is_visible && any_enabled { "btn btn-control btn-visible" } else { "btn btn-control btn-hidden" },
                    title: if is_visible { "Hide all overlays" } else { "Show enabled overlays" },
                    disabled: !any_enabled,
                    onclick: move |_| actions.toggle_visibility(),
                    if is_visible {
                        i { class: "fa-solid fa-eye" }
                        span { " Visible" }
                    } else {
                        i { class: "fa-solid fa-eye-slash" }
                        span { " Hidden" }
                    }
                }
                button {
                    class: if is_move_mode { "btn btn-control btn-unlocked" } else { "btn btn-control btn-locked" },
                    title: if is_move_mode { "Lock overlays in place" } else { "Unlock overlays to move and resize them" },
                    disabled: !is_visible || !any_enabled || is_rearrange,
                    onclick: move |_| actions.toggle_move_mode(),
                    if is_move_mode {
                        i { class: "fa-solid fa-lock-open" }
                        span { " Unlocked" }
                    } else {
                        i { class: "fa-solid fa-lock" }
                        span { " Locked" }
                    }
                }
                button {
                    class: if is_rearrange { "btn btn-control btn-rearrange btn-active" } else { "btn btn-control btn-rearrange" },
                    title: "Drag raid frames into a new order",
                    disabled: !is_visible || !raid_on || is_move_mode || raid_auto_hidden(),
                    onclick: move |_| actions.toggle_rearrange(),
                    i { class: "fa-solid fa-grip" }
                    span { " Rearrange" }
                }
                if ocr_enabled() {
                    button {
                        class: "btn btn-control",
                        title: "Read player names off the game's raid frames (OCR)",
                        disabled: !is_visible || !raid_on || raid_auto_hidden(),
                        onclick: move |_| actions.detect_names(),
                        i { class: "fa-solid fa-users-viewfinder" }
                        span { " Detect Names" }
                    }
                }
                button {
                    class: "btn btn-control btn-clear-frames",
                    title: "Clear raid frame assignments",
                    disabled: !is_visible || !raid_on,
                    onclick: move |_| actions.clear_raid_frames(),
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
                RecommendedSetup { overlays_enabled: enabled, move_mode }
            }

            div { class: "overlay-categories",
                for (category, defs) in overlay_catalog::categories() {
                    div { class: "overlay-category",
                        div { class: "category-header",
                            h4 { class: "category-title", "{category}" }
                            span { class: "category-count",
                                "{defs.iter().filter(|d| is_on(d.kind.config_key())).count()} of {defs.len()}"
                            }
                        }
                        div { class: "category-buttons",
                            for def in defs {
                                {
                                    let (kind, key) = (def.kind, def.kind.config_key());
                                    let on = is_on(key);
                                    rsx! {
                                        OverlayToggle {
                                            key: "{key}",
                                            label: kind.label(),
                                            icon: def.icon,
                                            title: def.title,
                                            active: on,
                                            tab_key: key,
                                            on_toggle: move |_| {
                                                spawn(async move {
                                                    if api::toggle_overlay(kind, on).await {
                                                        set_overlay_enabled(&mut enabled, key, !on);
                                                        if on && kind == OverlayType::Raid {
                                                            rearrange_mode.set(false);
                                                        }
                                                    }
                                                });
                                            },
                                            on_settings: open_settings,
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
    }
}
