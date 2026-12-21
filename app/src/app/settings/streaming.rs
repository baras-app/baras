use dioxus::prelude::*;

use crate::state::use_config;

use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{OverlayType, WEB_OVERLAY_URL};

/// Read by the browser source page (`stream_overlay.rs`)
const URL_OPTIONS: [(&str, &str); 4] = [
    (
        "?names=hide",
        "Show player roles in place of names on metric and challenge overlays",
    ),
    ("?names=hide-others", "Same, but keep your own name"),
    ("?only=dps,timers_a", "Show only the listed overlays"),
    ("?hide=raid", "Show every overlay except the listed ones"),
];

fn overlays() -> impl Iterator<Item = OverlayType> {
    crate::overlay_catalog::categories()
        .into_iter()
        .flat_map(|(_, defs)| defs.into_iter().map(|d| d.kind))
}

#[component]
pub(super) fn StreamingSection() -> Element {
    let config = use_config().value;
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
                            for kind in overlays() {
                                li { key: "{kind.config_key()}", code { {kind.config_key()} } span { {kind.label()} } }
                            }
                        }
                    }
                }
            }
        }
    }
}
