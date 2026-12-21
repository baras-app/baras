use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::replay_maps::ReplayMapSettings;
use super::rows::{SettingsGroup, SwitchRow};
use crate::state::{HistoryStateStoreExt, UiSessionStateStoreExt};
use crate::types::{AppConfig, Ui};

#[component]
pub(super) fn StatisticsSection(config: Signal<AppConfig>, ui_state: Ui) -> Element {
    rsx! {
        SettingsGroup { id: "set-stats", title: "Statistics",
            SwitchRow {
                label: "Current Patch Only",
                hint: "Boss Statistics, Raid Summaries, Dummy Parses and PvP show the newest patch until you pick patches yourself",
                checked: ui_state.history().filter().read().live_patch,
                on_change: move |on: bool| {
                    ui_state.history().filter().write().live_patch = on;
                    save_setting("settings", move |cfg| cfg.history_live_patch = on);
                },
            }
            SwitchRow {
                label: "Parsely Percentiles",
                hint: "Ranks players by discipline on operation boss kills. Downloads ratings from parsely.io once a day.",
                checked: config.read().parsely_percentiles,
                on_change: move |on: bool| {
                    save_setting("settings", move |cfg| cfg.parsely_percentiles = on);
                },
            }
            ReplayMapSettings { initial: config.read().replay_map_downloads }
        }
    }
}
