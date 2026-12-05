//! Profile list, create/rename/delete, and the conditions that switch profiles automatically.

use dioxus::prelude::*;

use super::profile_auto_switch::{AutoSwitchEditor, ProfileConditions, summary};
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{MAX_PROFILES, OverlaySettings};

#[component]
pub fn ProfilesSection(
    mut settings: Signal<OverlaySettings>,
    mut profile_names: Signal<Vec<String>>,
    mut active_profile: Signal<Option<String>>,
    mut overlays_enabled: Signal<std::collections::HashSet<String>>,
    mut overlays_visible: Signal<bool>,
    profile_guard: super::draft::ProfileSwitchGuard,
) -> Element {
    let mut new_profile_name = use_signal(String::new);
    let mut profile_status = use_signal(String::new);
    let mut renaming_profile: Signal<Option<String>> = use_signal(|| None);
    let mut rename_input = use_signal(String::new);
    let mut deleting_profile: Signal<Option<String>> = use_signal(|| None);
    let mut overwriting_profile: Signal<Option<String>> = use_signal(|| None);
    let mut toast = use_toast();

    // Conditions and default flag of every profile; reloaded whenever the list changes
    let mut profiles: Signal<Vec<ProfileConditions>> = use_signal(Vec::new);
    let mut editing_conditions: Signal<Option<String>> = use_signal(|| None);
    let reload_profiles = move || {
        spawn(async move {
            if let Some(config) = api::get_config().await {
                profiles.set(config.profiles.into_iter().map(ProfileConditions::from).collect());
            }
        });
    };
    use_effect(move || {
        let _ = profile_names.read();
        reload_profiles();
    });
    let characters = use_resource(|| async move {
        let mut names: Vec<String> = api::get_character_roster()
            .await
            .map(|roster| roster.rows.into_iter().map(|row| row.name).collect())
            .unwrap_or_default();
        names.sort();
        names.dedup();
        names
    });

    rsx! {
        div { class: "settings-section",
            h4 { "Profiles" }
            div { class: "collapsible-content",
                // Profile list
                div { class: "profile-list",
                        for name in profile_names().iter() {
                            {
                                let profile_name = name.clone();
                                let is_active = active_profile().as_ref() == Some(&profile_name);
                                let is_renaming = renaming_profile().as_ref() == Some(&profile_name);
                                let only_profile = profile_names().len() <= 1;
                                let editing = editing_conditions().as_ref() == Some(&profile_name);
                                rsx! {
                                    div { key: "{profile_name}", class: "profile-entry",
                                    div {
                                        class: if is_active { "profile-item active" } else { "profile-item" },
                                        // Profile name: inline rename input or static text
                                        if is_renaming {
                                            input {
                                                class: "profile-rename-input",
                                                r#type: "text",
                                                maxlength: "32",
                                                value: rename_input,
                                                autofocus: true,
                                                oninput: move |e| rename_input.set(e.value()),
                                                onkeydown: {
                                                    let old_name = profile_name.clone();
                                                    move |e: KeyboardEvent| {
                                                        if e.key() == Key::Enter {
                                                            let new_name = rename_input().trim().to_string();
                                                            let old = old_name.clone();
                                                            if new_name.is_empty() || new_name == old {
                                                                renaming_profile.set(None);
                                                                return;
                                                            }
                                                            spawn(async move {
                                                                if let Err(err) = api::rename_profile(&old, &new_name).await {
                                                                    toast.show(format!("Failed to rename: {}", err), ToastSeverity::Normal);
                                                                } else {
                                                                    profile_names.set(api::get_profile_names().await);
                                                                    active_profile.set(api::get_active_profile().await);
                                                                    profile_status.set(format!("Renamed '{}' to '{}'", old, new_name));
                                                                }
                                                                renaming_profile.set(None);
                                                            });
                                                        } else if e.key() == Key::Escape {
                                                            renaming_profile.set(None);
                                                        }
                                                    }
                                                },
                                            }
                                        } else {
                                            {
                                                let info = profiles.read().iter().find(|p| p.name == profile_name).cloned();
                                                let rule_summary = info.as_ref().map(|p| summary(&p.rule)).unwrap_or_default();
                                                let is_default = info.as_ref().is_some_and(|p| p.is_default);
                                                rsx! {
                                                    div { class: "profile-label",
                                                        span { class: "profile-name", "{profile_name}" }
                                                        if !rule_summary.is_empty() {
                                                            span { class: "profile-rule", "Switches in: {rule_summary}" }
                                                        }
                                                    }
                                                    if is_default {
                                                        span { class: "auto-switch-tag", title: "Loads when no profile's conditions match", "Default" }
                                                    }
                                                }
                                            }
                                        }
                                        div { class: "profile-actions",
                                            // Auto-switch conditions, edited under the row
                                            button {
                                                class: if editing { "btn btn-small btn-auto-switch active" } else { "btn btn-small btn-auto-switch" },
                                                title: "When this profile loads by itself: character, instance, group size, role",
                                                onclick: {
                                                    let pname = profile_name.clone();
                                                    move |_| {
                                                        let open = editing_conditions().as_ref() == Some(&pname);
                                                        editing_conditions.set((!open).then(|| pname.clone()));
                                                    }
                                                },
                                                i { class: if editing { "fa-solid fa-chevron-up" } else { "fa-solid fa-chevron-down" } }
                                                " Auto-switch"
                                            }
                                            // Load button
                                            button {
                                                class: "btn btn-small btn-load",
                                                disabled: is_active,
                                                onclick: {
                                                    let pname = profile_name.clone();
                                                    move |_| {
                                                        let pname = pname.clone();
                                                        profile_guard.confirm(move |_| { let pname = pname.clone(); spawn(async move {
                                                            if let Err(err) = api::load_profile(&pname).await {
                                                                toast.show(format!("Failed to load profile: {}", err), ToastSeverity::Normal);
                                                            } else {
                                                                active_profile.set(Some(pname.clone()));
                                                                profile_status.set(format!("Loaded '{}'", pname));
                                                                if let Some(config) = api::get_config().await {
                                                                    settings.set(config.overlay_settings);
                                                                }
                                                                if let Some(status) = api::get_overlay_status().await {
                                                                    overlays_visible.set(status.overlays_visible);
                                                                    overlays_enabled.set(status.enabled);
                                                                }
                                                            }
                                                        }); });
                                                    }
                                                },
                                                if is_active { "Active" } else { "Load" }
                                            }
                                            // Save button; overwriting a profile that isn't the open one is confirmed inline
                                            {
                                                let confirming = overwriting_profile().as_ref() == Some(&profile_name);
                                                rsx! {
                                                    if confirming { "Overwrite?" }
                                                    button {
                                                        class: "btn btn-small btn-update",
                                                        title: "Save the current overlays, positions and styles into this profile",
                                                        onclick: {
                                                            let pname = profile_name.clone();
                                                            move |_| {
                                                                let pname = pname.clone();
                                                                if !is_active && !confirming {
                                                                    overwriting_profile.set(Some(pname));
                                                                    return;
                                                                }
                                                                overwriting_profile.set(None);
                                                                spawn(async move {
                                                                    if let Err(err) = api::save_profile(&pname).await {
                                                                        toast.show(format!("Failed to save profile: {}", err), ToastSeverity::Normal);
                                                                    } else {
                                                                        active_profile.set(Some(pname.clone()));
                                                                        profile_status.set(format!("Saved '{}'", pname));
                                                                    }
                                                                });
                                                            }
                                                        },
                                                        if confirming {
                                                            "Yes"
                                                        } else {
                                                            i { class: "fa-solid fa-floppy-disk" }
                                                            " Save to profile"
                                                        }
                                                    }
                                                    if confirming {
                                                        button {
                                                            class: "btn btn-small",
                                                            onclick: move |_| overwriting_profile.set(None),
                                                            "No"
                                                        }
                                                    }
                                                }
                                            }
                                            // Rename button
                                            button {
                                                class: "btn btn-small btn-rename",
                                                title: "Rename profile",
                                                onclick: {
                                                    let pname = profile_name.clone();
                                                    move |_| {
                                                        rename_input.set(pname.clone());
                                                        renaming_profile.set(Some(pname.clone()));
                                                    }
                                                },
                                                i { class: "fa-solid fa-pen" }
                                            }
                                            // Delete button, confirmed inline
                                            if deleting_profile().as_ref() == Some(&profile_name) {
                                                "Delete?"
                                                button {
                                                    class: "btn btn-small btn-delete",
                                                    onclick: {
                                                        let pname = profile_name.clone();
                                                        move |_| {
                                                            let pname = pname.clone();
                                                            deleting_profile.set(None);
                                                            spawn(async move {
                                                                if let Err(err) = api::delete_profile(&pname).await {
                                                                    toast.show(format!("Failed to delete profile: {}", err), ToastSeverity::Normal);
                                                                } else {
                                                                    profile_names.set(api::get_profile_names().await);
                                                                    active_profile.set(api::get_active_profile().await);
                                                                    profile_status.set(format!("Deleted '{}'", pname));
                                                                    // Deleting the open profile switches to another one
                                                                    if let Some(config) = api::get_config().await {
                                                                        settings.set(config.overlay_settings);
                                                                    }
                                                                    if let Some(status) = api::get_overlay_status().await {
                                                                        overlays_visible.set(status.overlays_visible);
                                                                        overlays_enabled.set(status.enabled);
                                                                    }
                                                                }
                                                            });
                                                        }
                                                    },
                                                    "Yes"
                                                }
                                                button {
                                                    class: "btn btn-small",
                                                    onclick: move |_| deleting_profile.set(None),
                                                    "No"
                                                }
                                            } else {
                                                button {
                                                    class: "btn btn-small btn-delete",
                                                    title: if only_profile { "The last profile can't be deleted" } else { "Delete profile" },
                                                    disabled: only_profile,
                                                    onclick: {
                                                        let pname = profile_name.clone();
                                                        move |_| deleting_profile.set(Some(pname.clone()))
                                                    },
                                                    i { class: "fa-solid fa-trash" }
                                                }
                                            }
                                        }
                                    }
                                    if editing {
                                        AutoSwitchEditor {
                                            name: profile_name.clone(),
                                            profiles,
                                            characters: characters().unwrap_or_default(),
                                            on_changed: move |_| reload_profiles(),
                                        }
                                    }
                                    }
                                }
                            }
                        }
                    }

                // Create new profile
                {
                    let names = profile_names();
                    let suggested_name = {
                        let mut n = names.len() + 1;
                        loop {
                            let candidate = format!("Profile {n}");
                            if !names.iter().any(|existing| existing == &candidate) {
                                break candidate;
                            }
                            n += 1;
                        }
                    };
                    rsx! {
                        div { class: "profile-create",
                            input {
                                r#type: "text",
                                class: "profile-name-input",
                                placeholder: "Name for a copy of the current layout…",
                                maxlength: "32",
                                value: new_profile_name,
                                oninput: move |e| new_profile_name.set(e.value()),
                                onfocus: {
                                    let suggested = suggested_name.clone();
                                    move |_| {
                                        if new_profile_name().is_empty() {
                                            new_profile_name.set(suggested.clone());
                                        }
                                    }
                                },
                            }
                            button {
                                class: "btn btn-small btn-save",
                                disabled: new_profile_name().trim().is_empty() || profile_names().len() >= MAX_PROFILES,
                                onclick: move |_| {
                                    let name = new_profile_name().trim().to_string();
                                    if name.is_empty() { return; }
                                    spawn(async move {
                                        if let Err(err) = api::save_profile(&name).await {
                                            toast.show(format!("Failed to create profile: {}", err), ToastSeverity::Normal);
                                        } else {
                                            profile_names.set(api::get_profile_names().await);
                                            active_profile.set(Some(name.clone()));
                                            new_profile_name.set(String::new());
                                            profile_status.set(format!("Created '{}' from the current layout", name));
                                        }
                                    });
                                },
                                title: "Save the overlays, positions and styles you have now as a new profile",
                                "+ Save as new"
                            }
                        }
                    }
                }

                div { class: "profile-info",
                    i { class: "fa-solid fa-circle-info" }
                    div {
                        p {
                            "On each loading screen, the profile whose auto-switch conditions match best loads by itself. "
                            "Character beats instance, instance beats group size, group size beats role. "
                            "Group size only applies in flashpoints and operations. "
                            "Equal matches go to the profile higher in the list; with no match, the default profile loads."
                        }
                        p { "Save as new copies the overlays, positions and styles on screen now into a new profile and makes it the active one." }
                    }
                }

                if profile_names().len() >= MAX_PROFILES {
                    p { class: "hint hint-warning compact", "Maximum {MAX_PROFILES} profiles" }
                }
                if !profile_status().is_empty() {
                    p { class: "profile-status", "{profile_status}" }
                }

            }
        }
    }
}
