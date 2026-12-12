//! One-click starter overlays, offered on the Overlays page while none are enabled.

use dioxus::prelude::*;
use std::collections::HashSet;

use super::helpers::set_overlay_enabled;
use crate::api;
use crate::types::{MetricType, OverlayType};

const RECOMMENDED: [(OverlayType, &str); 5] = [
    (OverlayType::Metric(MetricType::Dps), "dps"),
    (OverlayType::Metric(MetricType::Hps), "hps"),
    (OverlayType::TimersA, "timers_a"),
    (OverlayType::Alerts, "alerts"),
    (OverlayType::BossHealth, "boss_health"),
];

#[component]
pub(super) fn RecommendedSetup(overlays_enabled: Signal<HashSet<String>>) -> Element {
    let mut busy = use_signal(|| false);

    rsx! {
        div { class: "recommended-setup",
            h4 { class: "recommended-setup-title", "Recommended Setup" }
            p { "Turn on the overlays most players start with: Damage, Healing, Timers A, Alerts and Boss Health." }
            button {
                class: "btn btn-primary btn-sm",
                disabled: busy(),
                onclick: move |_| async move {
                    busy.set(true);
                    // Marked enabled only at the end: the first one would hide this card,
                    // and the task ends with it
                    let mut on = Vec::new();
                    for (kind, key) in RECOMMENDED {
                        if api::toggle_overlay(kind, false).await {
                            on.push(key);
                        }
                    }
                    for key in on {
                        set_overlay_enabled(&mut overlays_enabled, key, true);
                    }
                    busy.set(false);
                },
                "Turn On Recommended"
            }
            p { class: "hint-subtle", "Healing? Raid Frames show HoTs, shields and debuffs on your group." }
            p { class: "hint-subtle",
                "Overlays need the game in Fullscreen (Windowed) or Windowed mode. They can't draw over exclusive Fullscreen."
            }
        }
    }
}
