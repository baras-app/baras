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
    let note = if enabled() {
        "Add ?names=hide to show roles in place of names (hide-others keeps yours), ?only=dps,timers_a to show only those overlays, ?hide=raid to leave some out."
    } else {
        ""
    };

    rsx! {
        div { "data-tip": "web-overlay",
            SettingsGroup { id: "set-stream", title: "Streaming", note,
                SwitchRow {
                    label: "Overlay Browser Source",
                    hint: "Mirrors your visible overlays to a page OBS can capture",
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
                }
            }
        }
    }
}
