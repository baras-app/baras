//! "Auto-switch when" editor: the conditions that load one profile automatically.

use dioxus::prelude::*;

use baras_types::{InstanceKind, OverlayProfile, ProfileMatch, Role};

use crate::api;
use crate::components::multi_select::{MultiSelect, plain_entries};
use crate::components::{ToastSeverity, use_toast};

const INSTANCES: [(InstanceKind, &str); 4] = [
    (InstanceKind::Operation, "Operations"),
    (InstanceKind::Flashpoint, "Flashpoints"),
    (InstanceKind::Pvp, "PvP"),
    (InstanceKind::OpenWorld, "Open World"),
];
const GROUP_SIZES: [(u8, &str); 3] = [(4, "4 players"), (8, "8 players"), (16, "16 players")];
const ROLES: [(Role, &str); 3] = [(Role::Tank, "Tank"), (Role::Healer, "Healer"), (Role::Dps, "DPS")];

/// What the editor shows of a profile
#[derive(Clone, PartialEq)]
pub struct ProfileConditions {
    pub name: String,
    pub rule: ProfileMatch,
    pub is_default: bool,
}

impl From<OverlayProfile> for ProfileConditions {
    fn from(p: OverlayProfile) -> Self {
        Self {
            name: p.name,
            rule: p.match_rule,
            is_default: p.is_default,
        }
    }
}

/// Labels of the picked values, in the table's order
fn labels<T: PartialEq + Copy>(table: &[(T, &str)], picked: &[T]) -> Vec<String> {
    table
        .iter()
        .filter(|(v, _)| picked.contains(v))
        .map(|(_, l)| l.to_string())
        .collect()
}

/// Values whose labels were picked, in the table's order
fn values<T: Copy>(table: &[(T, &str)], picked: &[String]) -> Vec<T> {
    table
        .iter()
        .filter(|(_, l)| picked.iter().any(|p| p == l))
        .map(|(v, _)| *v)
        .collect()
}

/// One-line summary of a profile's conditions, for its row
pub fn summary(rule: &ProfileMatch) -> String {
    [
        rule.characters.clone(),
        labels(&INSTANCES, &rule.instances),
        labels(&GROUP_SIZES, &rule.group_sizes),
        labels(&ROLES, &rule.roles),
    ]
    .into_iter()
    .filter(|set| !set.is_empty())
    .map(|set| set.join(" or "))
    .collect::<Vec<_>>()
    .join(" · ")
}

#[component]
pub fn AutoSwitchEditor(
    name: String,
    /// Every profile, in list order (ties go to the one higher up). Edits land here first, so a
    /// second pick before the save returns builds on the first
    mut profiles: Signal<Vec<ProfileConditions>>,
    /// Character names from the roster
    characters: Vec<String>,
    on_changed: EventHandler<()>,
) -> Element {
    let mut toast = use_toast();
    let Some(profile) = profiles.read().iter().find(|p| p.name == name).cloned() else {
        return rsx! {};
    };
    let rule = profile.rule.clone();

    let save = {
        let name = name.clone();
        move |rule: ProfileMatch| {
            let name = name.clone();
            if let Some(p) = profiles.write().iter_mut().find(|p| p.name == name) {
                p.rule = rule.clone();
            }
            spawn(async move {
                match api::set_profile_match(&name, &rule).await {
                    Ok(()) => on_changed.call(()),
                    Err(err) => toast.show(format!("Failed to save conditions: {err}"), ToastSeverity::Normal),
                }
            });
        }
    };

    // Characters no longer in the roster stay pickable so they can be removed
    let mut character_options = characters.clone();
    for c in &rule.characters {
        if !character_options.contains(c) {
            character_options.push(c.clone());
        }
    }
    let ties: Vec<String> = profiles
        .read()
        .iter()
        .filter(|p| p.name != name && rule.can_tie(&p.rule))
        .map(|p| p.name.clone())
        .collect();

    rsx! {
        div { class: "auto-switch-editor",
            div { class: "form-subsection-title", "Load Automatically When" }
                div { class: "field",
                    span { class: "field-label", "Character" }
                    div { class: "field-control",
                    MultiSelect {
                    any_label: "Any Character",
                    noun: "characters",
                    entries: plain_entries(&character_options),
                    picked: rule.characters.clone(),
                    on_change: {
                        let (rule, mut save) = (rule.clone(), save.clone());
                        move |picked: Vec<String>| save(ProfileMatch { characters: picked, ..rule.clone() })
                    },
                }
                }
                }
                div { class: "field",
                    span { class: "field-label", "Instance" }
                    div { class: "field-control",
                    MultiSelect {
                    any_label: "Any Instance",
                    noun: "instances",
                    entries: plain_entries(&INSTANCES.map(|(_, l)| l.to_string())),
                    picked: labels(&INSTANCES, &rule.instances),
                    on_change: {
                        let (rule, mut save) = (rule.clone(), save.clone());
                        move |picked: Vec<String>| {
                            save(ProfileMatch { instances: values(&INSTANCES, &picked), ..rule.clone() })
                        }
                    },
                }
                }
                }
                div { class: "field",
                    span { class: "field-label", "Group Size" }
                    div { class: "field-control",
                    MultiSelect {
                    any_label: "Any Size",
                    noun: "sizes",
                    entries: plain_entries(&GROUP_SIZES.map(|(_, l)| l.to_string())),
                    picked: labels(&GROUP_SIZES, &rule.group_sizes),
                    on_change: {
                        let (rule, mut save) = (rule.clone(), save.clone());
                        move |picked: Vec<String>| {
                            save(ProfileMatch { group_sizes: values(&GROUP_SIZES, &picked), ..rule.clone() })
                        }
                    },
                }
                }
                }
                div { class: "field",
                    span { class: "field-label", "Role" }
                    div { class: "field-control",
                    MultiSelect {
                    any_label: "Any Role",
                    noun: "roles",
                    entries: plain_entries(&ROLES.map(|(_, l)| l.to_string())),
                    picked: labels(&ROLES, &rule.roles),
                    on_change: {
                        let (rule, mut save) = (rule.clone(), save.clone());
                        move |picked: Vec<String>| save(ProfileMatch { roles: values(&ROLES, &picked), ..rule.clone() })
                    },
                }
                }
            }
            for other in ties {
                p { class: "hint hint-warning compact", "Can tie with '{other}'" }
            }
            label { class: "settings-check",
                input {
                    r#type: "radio",
                    checked: profile.is_default,
                    disabled: profile.is_default,
                    onchange: {
                        let name = name.clone();
                        move |_| {
                            let name = name.clone();
                            spawn(async move {
                                match api::set_default_profile(&name).await {
                                    Ok(()) => on_changed.call(()),
                                    Err(err) => toast.show(format!("Failed to set default: {err}"), ToastSeverity::Normal),
                                }
                            });
                        }
                    },
                }
                "Default When Nothing Matches"
            }
        }
    }
}
