//! Settings → General: window behavior, number and clock format, the
//! operation lockout reset hour, item ratings after names, and the tip of the day.

use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{NumberInput, ToastSeverity, use_toast};
use crate::display::Display;
use crate::types::{AppConfig, UiSessionState};

/// Two-choice segmented control: `options[1]` is `on`
#[component]
fn Choice(options: [&'static str; 2], on: bool, on_change: EventHandler<bool>) -> Element {
    rsx! {
        div { class: "filter-pills",
            for (i, label) in options.into_iter().enumerate() {
                button {
                    key: "{label}",
                    class: if on == (i == 1) { "seg active" } else { "seg" },
                    onclick: move |_| on_change.call(i == 1),
                    "{label}"
                }
            }
        }
    }
}

#[component]
pub(super) fn GeneralSection(
    config: Signal<AppConfig>,
    mut ui_state: Signal<UiSessionState>,
    mut european_number_format: Signal<bool>,
) -> Element {
    let mut toast = use_toast();
    let display = use_context::<Display>();
    let d = display.settings.read().clone();
    let mut minimize_to_tray = use_signal(|| config.read().minimize_to_tray);
    // The reset hour lives in characters.json with the rest of the character data
    let mut reset_hour = use_resource(|| async move { api::get_lockout_reset_hour().await.unwrap_or(12) });

    rsx! {
        SettingsGroup { id: "set-general", title: "General",
            SwitchRow {
                label: "Minimize to Tray on Close",
                checked: minimize_to_tray(),
                on_change: move |on: bool| {
                    minimize_to_tray.set(on);
                    save_setting("settings", move |cfg| cfg.minimize_to_tray = on);
                },
            }
            SettingRow { label: "Number Format",
                Choice {
                    options: ["1.50K", "1,50K"],
                    on: european_number_format(),
                    on_change: move |on: bool| {
                        european_number_format.set(on);
                        ui_state.write().european_number_format = on;
                        spawn(async move {
                            let Some(mut cfg) = api::get_config().await else { return };
                            cfg.european_number_format = on;
                            match api::update_config(&cfg).await {
                                Ok(()) => {
                                    api::refresh_overlay_settings().await;
                                }
                                Err(err) => toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal),
                            }
                        });
                    },
                }
            }
            SettingRow { label: "Clock",
                Choice {
                    options: ["24-Hour", "12-Hour"],
                    on: d.clock_12h,
                    on_change: move |on: bool| display.update(move |d| d.clock_12h = on),
                }
            }
            SettingRow {
                label: "Operation Reset Hour",
                hint: "Weekly lockouts reset Tuesday at this hour (UTC); Story resets daily",
                NumberInput {
                    value: reset_hour.read().unwrap_or(12) as f64,
                    min: 0.0,
                    max: 23.0,
                    on_change: move |v: f64| {
                        let h = v as u8;
                        spawn(async move {
                            match api::set_lockout_reset_hour(h).await {
                                Ok(true) => reset_hour.restart(),
                                _ => toast.show("Failed to save the reset hour", ToastSeverity::Normal),
                            }
                        });
                    },
                }
                span { class: "app-settings-unit", "UTC" }
            }
            SwitchRow {
                label: "Show Item Rating",
                hint: "Shows each player's item rating after their name, as logged at the start of each pull.",
                checked: d.show_item_rating,
                on_change: move |on: bool| display.update(move |d| d.show_item_rating = on),
            }
            SwitchRow {
                label: "Tip of the Day",
                checked: d.show_tips,
                on_change: move |on: bool| display.update(move |d| d.show_tips = on),
            }
        }
    }
}
