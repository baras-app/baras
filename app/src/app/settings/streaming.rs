//! Settings → Streaming: the overlay browser source for OBS.

use dioxus::prelude::*;

use super::super::helpers::OVERLAY_CATEGORIES;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{AppConfig, MetricType, WEB_OVERLAY_URL};

/// Query options the browser source page reads (`stream_overlay.rs`)
const URL_OPTIONS: [(&str, &str); 4] = [
    (
        "?names=hide",
        "Show player roles in place of names on metric and challenge overlays",
    ),
    ("?names=hide-others", "Same, but keep your own name"),
    ("?only=dps,timers_a", "Show only the listed overlays"),
    ("?hide=raid", "Show every overlay except the listed ones"),
];

/// (name for ?only / ?hide, label) of every overlay, in the Overlays tab's order
fn overlay_names() -> impl Iterator<Item = (&'static str, &'static str)> {
    MetricType::all()
        .iter()
        .map(|m| (m.config_key(), m.label()))
        .chain(
            OVERLAY_CATEGORIES
                .iter()
                .flat_map(|(_, defs)| defs.iter().map(|d| (d.key, d.label))),
        )
        .chain([("enemy_frames", "Enemy Frames"), ("pvp_scorecard", "PvP Scorecard")])
}

#[component]
pub(super) fn StreamingSection(config: Signal<AppConfig>) -> Element {
    let mut toast = use_toast();
    let mut enabled = use_signal(|| config.read().web_overlay_enabled);
    rsx! {
        div { "data-tip": "web-overlay",
            SettingsGroup {
                id: "set-stream",
                title: "Streaming",
                desc: "Shows the overlays you can see on a local web page. Add its address to OBS or another streaming app as a browser source to put them on stream.",
                SwitchRow {
                    label: "Overlay Browser Source",
                    checked: enabled(),
                    on_change: move |on: bool| {
                        let previous = enabled();
                        enabled.set(on);
                        spawn(async move {
                            if let Err(err) = api::set_web_overlay_enabled(on).await {
                                enabled.set(previous);
                                toast.show(format!("Failed to change web overlay: {err}"), ToastSeverity::Normal);
                            }
                        });
                    },
                }
                if enabled() {
                    SettingRow { label: "Address",
                        code { class: "web-overlay-url", "{WEB_OVERLAY_URL}" }
                    }
                    p { class: "hint app-settings-sub", "Options to add to the address. Join several with &, e.g. ?only=dps,hps&names=hide" }
                    ul { class: "app-settings-ref",
                        for (option, what) in URL_OPTIONS {
                            li { key: "{option}", code { "{option}" } span { "{what}" } }
                        }
                    }
                    details { class: "app-settings-shortcuts",
                        summary { "Overlay Names" }
                        ul { class: "app-settings-ref",
                            for (key, label) in overlay_names() {
                                li { key: "{key}", code { "{key}" } span { "{label}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}
