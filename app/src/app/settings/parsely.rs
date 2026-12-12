//! Settings → Parsely: credentials and the guild list.

use dioxus::prelude::*;

use super::super::helpers::{add_parsely_guild, save_parsely_guild_fields, save_setting};
use super::rows::{SettingRow, SettingsGroup};
use crate::types::AppConfig;

#[component]
pub(super) fn ParselySettings(
    config: Signal<AppConfig>,
    mut guilds: Signal<Vec<String>>,
    mut selected_guild: Signal<Option<String>>,
) -> Element {
    let mut guild_input = use_signal(String::new);
    let mut username = use_signal(|| config.read().parsely.username.clone());
    let mut password = use_signal(|| config.read().parsely.password.clone());

    rsx! {
        SettingsGroup {
            id: "set-parsely",
            title: "Parsely",
            note: "Optional. Lets uploads go to your account and guild.",
            SettingRow { label: "Username",
                input {
                    class: "input input-sm",
                    r#type: "text",
                    placeholder: "Optional",
                    value: username,
                    oninput: move |e| username.set(e.value()),
                    // Saved when the field is left
                    onchange: move |e| {
                        let v = e.value();
                        save_setting("Parsely Username", move |cfg| cfg.parsely.username = v);
                    },
                }
            }
            SettingRow { label: "Password",
                input {
                    class: "input input-sm",
                    r#type: "password",
                    placeholder: "Optional",
                    value: password,
                    oninput: move |e| password.set(e.value()),
                    onchange: move |e| {
                        let v = e.value();
                        save_setting("Parsely Password", move |cfg| cfg.parsely.password = v);
                    },
                }
            }
            SettingRow { label: "Guilds",
                div { class: "parsely-guilds-field",
                    if !guilds.read().is_empty() {
                        div { class: "parsely-guilds-chips",
                            for (idx, guild) in guilds.read().iter().enumerate() {
                                {
                                    let name = guild.clone();
                                    rsx! {
                                        span {
                                            key: "{name}-{idx}",
                                            class: "chip",
                                            "{name}"
                                            button {
                                                class: "chip-remove",
                                                title: "Remove guild",
                                                onclick: move |_| {
                                                    let (guilds_snapshot, selected_snapshot) = {
                                                        let mut list = guilds.write();
                                                        list.retain(|g| g != &name);
                                                        let still_has_selected = selected_guild
                                                            .read()
                                                            .as_deref()
                                                            .map(|s| list.iter().any(|g| g == s))
                                                            .unwrap_or(false);
                                                        if !still_has_selected {
                                                            selected_guild.set(list.first().cloned());
                                                        }
                                                        (list.clone(), selected_guild.read().clone())
                                                    };
                                                    save_parsely_guild_fields(
                                                        guilds_snapshot,
                                                        selected_snapshot,
                                                    );
                                                },
                                                "×"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "parsely-guilds-add",
                        input {
                            class: "input input-sm",
                            r#type: "text",
                            placeholder: "Add a guild",
                            value: guild_input,
                            oninput: move |e| guild_input.set(e.value()),
                            onkeydown: move |e| {
                                if e.key() == Key::Enter {
                                    add_parsely_guild(
                                        guild_input,
                                        guilds,
                                        selected_guild,
                                    );
                                }
                            }
                        }
                        button {
                            class: "btn btn-sm",
                            onclick: move |_| {
                                add_parsely_guild(
                                    guild_input,
                                    guilds,
                                    selected_guild,
                                );
                            },
                            "Add"
                        }
                    }
                }
            }
        }
    }
}
