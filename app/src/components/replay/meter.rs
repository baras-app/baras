//! Box over the map listing each player's damage or healing per second so far.
//! A PvP match lists each team on its own, with its own total.

use dioxus::prelude::*;

use baras_types::{PvpFaction, formatting};

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use crate::components::class_icons::get_class_icon;

#[component]
pub(super) fn RaidMeter(healing: bool) -> Element {
    let state = use_context::<ReplayState>();
    let entities = &state.loaded.data.entities;
    let rows = state.loaded.meter((state.time)(), healing);
    // Bars are a share of the best rate of either team
    let top = rows.first().map_or(1.0, |(_, rate)| rate.max(1.0));
    let (enemies, friends): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(index, _)| entities[*index].faction == Some(PvpFaction::Enemy));
    let compact = |v: f32| formatting::format_compact(v as i64, state.european);
    let (which, class, title) = if healing {
        (FloatBox::MeterHps, "replay-meter hps", "HPS")
    } else {
        (FloatBox::MeterDps, "replay-meter dps", "DPS")
    };
    let teams = if enemies.is_empty() {
        vec![(title.to_string(), "", friends)]
    } else {
        vec![
            (format!("{title} · Friends"), "team-friendly", friends),
            (format!("{title} · Enemies"), "team-enemy", enemies),
        ]
    };

    rsx! {
        Floating { which, class,
            for (title, team, rows) in teams {
                div { key: "{team}", class: "replay-meter-head",
                    span { "{title}" }
                    span { class: "replay-meter-value",
                        "{compact(rows.iter().map(|(_, rate)| rate).sum())}"
                    }
                }
                for (index, rate) in rows {
                    div { key: "{entities[index].id}", class: "replay-meter-row {team}",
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
}
