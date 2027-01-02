use dioxus::prelude::*;

use super::draft::ProfileSwitchGuard;
use super::profile_auto_switch::{AutoSwitchEditor, ProfileConditions, summary};
use super::profile_map::{ProfileMap, ProfileMaps};
use super::profile_sync::ProfileSync;
use crate::api;
use crate::components::modal::ConfirmDialog;
use crate::components::{ToastSeverity, use_toast};
use crate::state::use_config;
use crate::types::MAX_PROFILES;

#[derive(Clone, Copy, PartialEq)]
enum Asking {
    Overwrite,
    Delete,
}

/// Under the overlay list: a card per profile to switch between them, and the editor of the one opened
#[component]
pub fn ProfilesSection(profile_guard: ProfileSwitchGuard) -> Element {
    let sync = use_context::<ProfileSync>();
    let mut active_profile = sync.active_profile;
    let mut toast = use_toast();
    let config = use_config().value;

    let conditions = move || {
        config
            .read()
            .profiles
            .iter()
            .cloned()
            .map(ProfileConditions::from)
            .collect()
    };
    // Follows the config; the editor writes here first so quick picks build on each other
    let mut profiles: Signal<Vec<ProfileConditions>> = use_signal(conditions);
    use_effect(move || profiles.set(conditions()));
    let screens = use_resource(api::get_screens);
    let maps = use_memo(move || {
        let screens = screens.read();
        ProfileMaps::new(&config.read().profiles, screens.as_deref().unwrap_or_default())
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

    let mut editing = sync.editing;
    use_drop(move || editing.set(None));
    let mut asking: Signal<Option<Asking>> = use_signal(|| None);
    let open = editing().filter(|name| profiles.read().iter().any(|p| p.name == *name));
    let is_full = profiles.read().len() >= MAX_PROFILES;

    let create = move |_| {
        let name = (profiles.read().len() + 1..)
            .map(|n| format!("Profile {n}"))
            .find(|name| profiles.read().iter().all(|p| !p.name.eq_ignore_ascii_case(name)))
            .unwrap_or_default();
        spawn(async move {
            if let Err(err) = api::save_profile(&name).await {
                toast.show(format!("Failed to create profile: {err}"), ToastSeverity::Normal);
            } else {
                sync.reload_names().await;
                editing.set(Some(name));
            }
        });
    };
    let rename = move |(old, new): (String, String)| {
        spawn(async move {
            if let Err(err) = api::rename_profile(&old, &new).await {
                toast.show(format!("Failed to rename: {err}"), ToastSeverity::Normal);
            } else {
                editing.set(Some(new));
                sync.reload_names().await;
            }
        });
    };
    let overwrite = move |name: String| {
        spawn(async move {
            if let Err(err) = api::save_profile(&name).await {
                toast.show(format!("Failed to save profile: {err}"), ToastSeverity::Normal);
            } else {
                toast.show(format!("Saved the current layout to '{name}'"), ToastSeverity::Success);
                active_profile.set(Some(name));
            }
        });
    };
    let delete = move |name: String| {
        spawn(async move {
            let was_active = active_profile.peek().as_deref() == Some(name.as_str());
            if let Err(err) = api::delete_profile(&name).await {
                toast.show(format!("Failed to delete profile: {err}"), ToastSeverity::Normal);
            } else if was_active {
                // Deleting the open profile switches to another one
                sync.reload().await;
            } else {
                sync.reload_names().await;
            }
        });
    };

    rsx! {
        section { class: "profiles-section", aria_label: "Overlay profiles", "data-tip": "overlay-profiles",
            if let Some(name) = open.clone() {
                div { key: "{name}", class: "profile-editor",
                    div { class: "profile-editor-head",
                        input {
                            r#type: "text",
                            class: "input profile-name-input",
                            aria_label: "Profile name",
                            maxlength: "32",
                            value: "{name}",
                            onchange: {
                                let old = name.clone();
                                move |e: Event<FormData>| {
                                    let new = e.value().trim().to_string();
                                    if !new.is_empty() && new != old {
                                        rename((old.clone(), new));
                                    }
                                }
                            },
                        }
                        if active_profile().as_ref() != Some(&name) {
                            button {
                                class: "btn btn-sm",
                                title: "Save the current overlays, positions and styles into this profile",
                                onclick: move |_| asking.set(Some(Asking::Overwrite)),
                                i { class: "fa-solid fa-floppy-disk" }
                                " Copy Current Layout Here"
                            }
                        }
                        button {
                            class: "btn btn-sm btn-danger",
                            title: if profiles.read().len() <= 1 { "The last profile can't be deleted" } else { "Delete profile" },
                            disabled: profiles.read().len() <= 1,
                            onclick: move |_| asking.set(Some(Asking::Delete)),
                            i { class: "fa-solid fa-trash" }
                            " Delete"
                        }
                        button {
                            class: "btn btn-sm btn-ghost profile-editor-close",
                            title: "Close (Esc)",
                            "data-esc-close": true,
                            onclick: move |_| editing.set(None),
                            i { class: "fa-solid fa-xmark" }
                        }
                    }
                    AutoSwitchEditor {
                        name: name.clone(),
                        profiles,
                        characters: characters().unwrap_or_default(),
                    }
                }
            }
            div { class: "profile-cards",
                for profile in profiles() {
                    {
                        let name = profile.name.clone();
                        let is_active = active_profile().as_ref() == Some(&name);
                        let is_open = open.as_ref() == Some(&name);
                        let when = match summary(&profile.rule) {
                            rule if !rule.is_empty() => rule,
                            _ if profile.is_default => "Default".to_string(),
                            _ => "No auto switch".to_string(),
                        };
                        let (pick, edit) = (name.clone(), name.clone());
                        rsx! {
                            div { key: "{name}", class: if is_active { "profile-card active" } else { "profile-card" },
                                button {
                                    class: "profile-card-pick",
                                    aria_pressed: is_active,
                                    title: if is_active { "In use" } else { "Switch to this profile" },
                                    onclick: move |_| {
                                        if !is_active {
                                            sync.switch_to(pick.clone(), profile_guard, toast);
                                        } else if editing.peek().is_some() {
                                            editing.set(Some(pick.clone()));
                                        }
                                    },
                                    ProfileMap { maps, name: name.clone() }
                                    span { class: "profile-card-name", "{name}" }
                                    span { class: "profile-card-when", title: "{when}", "{when}" }
                                }
                                button {
                                    class: if is_open { "profile-card-edit active" } else { "profile-card-edit" },
                                    title: "Edit this profile",
                                    aria_expanded: is_open,
                                    onclick: move |_| editing.set((!is_open).then(|| edit.clone())),
                                    i { class: "fa-solid fa-pen" }
                                }
                            }
                        }
                    }
                }
                div { class: "profile-card",
                    button {
                        class: "profile-card-pick profile-card-new",
                        disabled: is_full,
                        title: if is_full { "{MAX_PROFILES} profiles is the most you can have" } else { "Copy current settings to a new profile" },
                        onclick: create,
                        ProfileMap { maps, name: "",
                            i { class: "fa-solid fa-plus" }
                        }
                        span { class: "profile-card-name", "New Profile" }
                    }
                }
            }
        }
        if let (Some(name), Some(ask)) = (open, asking()) {
            ConfirmDialog {
                question: match ask {
                    Asking::Overwrite => format!("Replace the layout of '{name}'?"),
                    Asking::Delete => format!("Delete '{name}'?"),
                },
                consequence: match ask {
                    Asking::Overwrite => "Its overlays, positions and styles are replaced with the ones you have now.",
                    Asking::Delete => "Its overlays, positions and styles are gone for good.",
                },
                confirm_label: match ask {
                    Asking::Overwrite => "Replace",
                    Asking::Delete => "Delete",
                },
                on_confirm: move |_| {
                    asking.set(None);
                    match ask {
                        Asking::Overwrite => overwrite(name.clone()),
                        Asking::Delete => delete(name.clone()),
                    }
                },
                on_cancel: move |_| asking.set(None),
            }
        }
    }
}
