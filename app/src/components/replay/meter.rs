//! Box over the map listing each player's damage or healing per second so far

use dioxus::prelude::*;

use baras_types::formatting;

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use crate::components::class_icons::get_class_icon;

#[component]
pub(super) fn RaidMeter() -> Element {
    let state = use_context::<ReplayState>();
    let mut healing = use_signal(|| false);
    if !(state.show_meter)() {
        return rsx! {};
    }
    let rows = state.loaded.meter((state.time)(), healing());
    let total: f32 = rows.iter().map(|(_, rate)| rate).sum();
    let top = rows.first().map_or(1.0, |(_, rate)| rate.max(1.0));
    let compact = |v: f32| formatting::format_compact(v as i64, state.european);
    let entities = &state.loaded.data.entities;

    rsx! {
        Floating { which: FloatBox::Meter, class: "replay-meter",
            div { class: "replay-meter-head",
                for (label, is_healing) in [("DPS", false), ("HPS", true)] {
                    button {
                        key: "{label}",
                        class: if healing() == is_healing { "replay-meter-tab active" } else { "replay-meter-tab" },
                        // A click, not the start of a drag
                        onmousedown: move |e| e.stop_propagation(),
                        onclick: move |_| healing.set(is_healing),
                        "{label}"
                    }
                }
                span { class: "replay-meter-value", "{compact(total)}" }
            }
            for (index, rate) in rows {
                div { key: "{entities[index].id}", class: "replay-meter-row",
                    div { class: "replay-meter-bar", style: "width: {rate * 100.0 / top:.1}%" }
                    if let Some(src) = entities[index].class_icon.as_deref().and_then(get_class_icon) {
                        img { class: "class-icon", src: *src, alt: "" }
                    }
                    span { class: "replay-meter-name", "{entities[index].name}" }
                    span { class: "replay-meter-value", "{compact(rate)}" }
                }
            }
        }
    }
}
