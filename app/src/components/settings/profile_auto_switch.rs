use dioxus::prelude::*;

use baras_types::{InstanceKind, OverlayProfile, ProfileMatch, Role};

use crate::api;
use crate::components::multi_select::{MultiSelect, plain_entries};
use crate::components::{ToastSeverity, use_toast};

const GROUP_SIZES: [(u8, &str); 3] = [(4, "4 players"), (8, "8 players"), (16, "16 players")];
const ROLES: [(Role, &str); 3] = [(Role::Tank, "Tank"), (Role::Healer, "Healer"), (Role::Dps, "DPS")];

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

fn instances() -> [(InstanceKind, &'static str); 4] {
    InstanceKind::ALL.map(|kind| (kind, kind.label()))
}

fn labels<T: PartialEq + Copy>(table: &[(T, &str)], picked: &[T]) -> Vec<String> {
    table
        .iter()
        .filter(|(v, _)| picked.contains(v))
        .map(|(_, l)| l.to_string())
        .collect()
}

fn values<T: Copy>(table: &[(T, &str)], picked: &[String]) -> Vec<T> {
    table
        .iter()
        .filter(|(_, l)| picked.iter().any(|p| p == l))
        .map(|(v, _)| *v)
        .collect()
}

/// "Operations, 8 or 16 players, Healer"
pub fn summary(rule: &ProfileMatch) -> String {
    let sizes: Vec<String> = GROUP_SIZES
        .iter()
        .filter(|(n, _)| rule.group_sizes.contains(n))
        .map(|(n, _)| n.to_string())
        .collect();
    let mut parts = vec![
        rule.characters.join(" or "),
        labels(&instances(), &rule.instances).join(" or "),
        sizes.join(" or "),
        labels(&ROLES, &rule.roles).join(" or "),
    ];
    if !sizes.is_empty() {
        parts[2].push_str(" players");
    }
    parts.retain(|part| !part.is_empty());
    parts.join(", ")
}

#[component]
pub fn AutoSwitchEditor(
    name: String,
    /// List order (ties go to the one higher up). Edits land here first, so a second pick before the save returns builds on the first
    mut profiles: Signal<Vec<ProfileConditions>>,
    characters: Vec<String>,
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
                if let Err(err) = api::set_profile_match(&name, &rule).await {
                    toast.show(format!("Failed to save conditions: {err}"), ToastSeverity::Normal);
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
                    entries: plain_entries(&instances().map(|(_, l)| l.to_string())),
                    picked: labels(&instances(), &rule.instances),
                    on_change: {
                        let (rule, mut save) = (rule.clone(), save.clone());
                        move |picked: Vec<String>| {
                            save(ProfileMatch { instances: values(&instances(), &picked), ..rule.clone() })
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
            label { class: "settings-check", title: if profile.is_default { "To change it, make another profile the default" } else { "Loads when no other profile matches" },
                input {
                    r#type: "checkbox",
                    checked: profile.is_default,
                    disabled: profile.is_default,
                    onchange: {
                        let name = name.clone();
                        move |_| {
                            let name = name.clone();
                            let before = profiles.peek().clone();
                            for p in profiles.write().iter_mut() {
                                p.is_default = p.name == name;
                            }
                            spawn(async move {
                                if let Err(err) = api::set_default_profile(&name).await {
                                    profiles.set(before);
                                    toast.show(format!("Failed to set default: {err}"), ToastSeverity::Normal);
                                }
                            });
                        }
                    },
                }
                "Use as Default"
            }
            p { class: "hint compact",
                "If several profiles match, the most specific one loads: character, then instance, group size and role. On a tie, the one listed first. Group size only counts in operations and flashpoints."
            }
        }
    }
}
