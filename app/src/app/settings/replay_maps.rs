//! Replay maps row of Settings → Statistics: map downloads and the maps kept on this computer.

use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::rows::SwitchRow;
use crate::api;

#[component]
pub(super) fn ReplayMapSettings(initial: bool) -> Element {
    let mut downloads = use_signal(|| initial);
    // Bytes of downloaded maps on disk
    let mut stored = use_resource(api::get_replay_map_storage);
    let stored_mb = stored.read().unwrap_or(0) as f64 / 1_000_000.0;

    rsx! {
        SwitchRow {
            label: "Replay Maps",
            hint: format!("1–5 MB per operation, downloaded on first replay · {stored_mb:.1} MB stored"),
            checked: downloads(),
            on_change: move |on: bool| {
                downloads.set(on);
                save_setting("settings", move |cfg| cfg.replay_map_downloads = on);
            },
            button {
                class: "btn btn-sm",
                disabled: stored_mb == 0.0,
                onclick: move |_| {
                    spawn(async move {
                        api::clear_replay_maps().await;
                        stored.restart();
                    });
                },
                "Clear"
            }
        }
    }
}
