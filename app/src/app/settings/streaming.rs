//! Settings → Streaming: the overlay browser source for OBS.

use dioxus::prelude::*;

use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{AppConfig, WEB_OVERLAY_URL};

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
                    p { class: "hint", "Add to the address:" }
                    p { class: "hint", "?names=hide shows player roles in place of names; ?names=hide-others keeps your own name." }
                    p { class: "hint", "?only=dps,timers_a shows only those overlays; ?hide=raid leaves some out." }
                }
            }
        }
    }
}
