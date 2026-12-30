use dioxus::prelude::*;

use crate::state::{Config, use_config};

use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::segmented::Segmented;
use crate::components::{NumberInput, ToastSeverity, use_toast};
use crate::display::Display;
use crate::types::Ui;

#[component]
pub(super) fn GeneralSection(mut ui_state: Ui) -> Element {
    let config = use_config().value;
    let mut toast = use_toast();
    let display = use_context::<Display>();
    let d = display.settings.read().clone();
    let minimize_to_tray = use_memo(move || config.read().minimize_to_tray);
    let follow_data_explorer = use_memo(move || config.read().overlay_behavior.follow_data_explorer);
    // The reset hour lives in characters.json with the rest of the character data
    let mut reset_hour = use_resource(|| async move { api::get_lockout_reset_hour().await.unwrap_or(12) });

    rsx! {
        SettingsGroup { id: "set-general", title: "General",
            SwitchRow {
                label: "Minimize to Tray on Close",
                checked: minimize_to_tray(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.minimize_to_tray = on);
                },
            }
            SwitchRow {
                label: "Overlays Follow Analysis",
                hint: "Overlays display the fight selected in the Analysis tab",
                checked: follow_data_explorer(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.overlay_behavior.follow_data_explorer = on);
                },
            }
            SettingRow { label: "Number Format",
                Segmented {
                    value: config.read().european_number_format,
                    options: vec![(false, "1.50K"), (true, "1,50K")],
                    on_change: move |on: bool| {
                        spawn(async move {
                            match api::patch_config(|cfg| cfg.european_number_format = on).await {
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
                Segmented {
                    value: d.clock_12h,
                    options: vec![(false, "24-Hour"), (true, "12-Hour")],
                    on_change: move |on: bool| display.update(move |d| d.clock_12h = on),
                }
            }
            SettingRow {
                label: "Pull Start Times",
                hint: "What the Data Explorer sidebar shows beside each pull",
                Segmented {
                    value: d.start_since_entry,
                    options: vec![(false, "Clock"), (true, "Since Entry")],
                    on_change: move |on: bool| display.update(move |d| d.start_since_entry = on),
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
