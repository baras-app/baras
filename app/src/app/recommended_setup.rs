//! One-click starter overlays, offered on the Overlays page while none are enabled.

use dioxus::prelude::*;
use std::collections::HashSet;

use super::helpers::set_overlay_enabled;
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{MetricType, OverlayType};

const RECOMMENDED: [(OverlayType, &str); 5] = [
    (OverlayType::Metric(MetricType::Dps), "dps"),
    (OverlayType::Metric(MetricType::Hps), "hps"),
    (OverlayType::TimersA, "timers_a"),
    (OverlayType::Alerts, "alerts"),
    (OverlayType::BossHealth, "boss_health"),
];

#[component]
pub(super) fn RecommendedSetup(overlays_enabled: Signal<HashSet<String>>, move_mode: Signal<bool>) -> Element {
    let mut busy = use_signal(|| false);
    let mut toast = use_toast();

    // The same card as the overlay categories below it
    rsx! {
        div { class: "overlay-category mb-md text-left",
            div { class: "category-header",
                h4 { class: "category-title", "Basic Setup" }
            }
            div { class: "flex flex-wrap items-center gap-md",
                div { class: "text-sm text-muted",
                    div { "Damage, Healing, Timers A, Alerts and Boss Health" }
                    div { class: "mt-sm", "Healers: turn on Raid Frames to see your HoTs." }
                    div { class: "mt-sm", "Not seeing overlays in game? Set SWTOR's display mode to Fullscreen (Windowed)." }
                }
                button {
                    class: "btn btn-primary btn-sm ml-auto",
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
                        // Timers, Alerts and Boss Health draw nothing out of combat, so unlock
                        // to show them with sample data
                        if !on.is_empty() && !move_mode() && api::toggle_move_mode().await == Ok(true) {
                            move_mode.set(true);
                            toast.show(
                                "Overlays are unlocked with sample data. Drag them into place, then click Unlocked to lock them.",
                                ToastSeverity::Info,
                            );
                        }
                        for key in on {
                            set_overlay_enabled(&mut overlays_enabled, key, true);
                        }
                        busy.set(false);
                    },
                    "Turn On"
                }
            }
        }
    }
}
