//! Box over the map listing each player's damage or healing per second so far

use dioxus::prelude::*;

use baras_types::formatting;

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use crate::components::class_icons::get_class_icon;

#[component]
pub(super) fn RaidMeter(healing: bool) -> Element {
    let state = use_context::<ReplayState>();
    let rows = state.loaded.meter((state.time)(), healing);
    let total: f32 = rows.iter().map(|(_, rate)| rate).sum();
    let top = rows.first().map_or(1.0, |(_, rate)| rate.max(1.0));
    let compact = |v: f32| formatting::format_compact(v as i64, state.european);
    let entities = &state.loaded.data.entities;
    let (which, class, title) = if healing {
        (FloatBox::MeterHps, "replay-meter hps", "HPS")
    } else {
        (FloatBox::MeterDps, "replay-meter dps", "DPS")
    };

    rsx! {
        Floating { which, class,
            div { class: "replay-meter-head",
                span { "{title}" }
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
