//! Settings → Statistics: which patches the statistics pages show, Parsely
//! percentiles in Encounter Analysis, and replay map downloads.

use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::replay_maps::ReplayMapSettings;
use super::rows::{SettingsGroup, SwitchRow};
use crate::types::{AppConfig, UiSessionState};

#[component]
pub(super) fn StatisticsSection(config: Signal<AppConfig>, mut ui_state: Signal<UiSessionState>) -> Element {
    let mut percentiles = use_signal(|| config.read().parsely_percentiles);

    rsx! {
        SettingsGroup { id: "set-stats", title: "Statistics",
            SwitchRow {
                label: "Current Patch Only",
                hint: "Boss Statistics, Raid Summaries, Dummy Parses and PvP show the newest patch until you pick patches yourself",
                checked: ui_state.read().history.filter.live_patch,
                on_change: move |on: bool| {
                    ui_state.write().history.filter.live_patch = on;
                    save_setting("settings", move |cfg| cfg.history_live_patch = on);
                },
            }
            SwitchRow {
                label: "Parsely Percentiles",
                hint: "Ranks players by discipline on operation boss kills. Downloads ratings from parsely.io once a day.",
                checked: percentiles(),
                on_change: move |on: bool| {
                    percentiles.set(on);
                    ui_state.write().parsely_percentiles = on;
                    save_setting("settings", move |cfg| cfg.parsely_percentiles = on);
                },
            }
            ReplayMapSettings { initial: config.read().replay_map_downloads }
        }
    }
}
