use dioxus::prelude::*;

use crate::state::Config;

use super::super::helpers::{add_parsely_guild, remove_parsely_guild};
use super::rows::{SettingRow, SettingsGroup};
use crate::types::AppConfig;

#[component]
pub(super) fn ParselySettings(config: Signal<AppConfig>) -> Element {
    let guilds = config.read().parsely.guilds.clone();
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
                    onchange: move |e| {
                        let v = e.value();
                        Config::save("Parsely Username", move |cfg| cfg.parsely.username = v);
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
                        Config::save("Parsely Password", move |cfg| cfg.parsely.password = v);
                    },
                }
            }
            SettingRow { label: "Guilds",
                div { class: "parsely-guilds-field",
                    if !guilds.is_empty() {
                        div { class: "parsely-guilds-chips",
                            for (idx, guild) in guilds.iter().enumerate() {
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
                                                onclick: move |_| remove_parsely_guild(name.clone()),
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
                                    add_parsely_guild(guild_input, config);
                                }
                            }
                        }
                        button {
                            class: "btn btn-sm",
                            onclick: move |_| {
                                add_parsely_guild(guild_input, config);
                            },
                            "Add"
                        }
                    }
                }
            }
        }
    }
}
