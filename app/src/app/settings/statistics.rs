use dioxus::prelude::*;

use super::replay_maps::ReplayMapSettings;
use super::rows::{SettingsGroup, SwitchRow};
use crate::state::{Config, HistoryStateStoreExt, UiSessionStateStoreExt, use_config};
use crate::types::Ui;

#[component]
pub(super) fn StatisticsSection(ui_state: Ui) -> Element {
    let config = use_config().value;
    rsx! {
        SettingsGroup { id: "set-stats", title: "Statistics",
            SwitchRow {
                label: "Current Patch Only",
                hint: "Boss Statistics, Raid Summaries, Dummy Parses and PvP show the newest patch until you pick patches yourself",
                checked: ui_state.history().filter().read().live_patch,
                on_change: move |on: bool| {
                    ui_state.history().filter().write().live_patch = on;
                    Config::save("settings", move |cfg| cfg.history_live_patch = on);
                },
            }
            SwitchRow {
                label: "Parsely Percentiles",
                hint: "Ranks players by discipline on operation boss kills. Downloads ratings from parsely.io once a day.",
                checked: config.read().parsely_percentiles,
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.parsely_percentiles = on);
                },
            }
            ReplayMapSettings { initial: config.read().replay_map_downloads }
        }
    }
}
