//! Box over the map naming a highlighted entity: who it is, its health,
//! target and what it is casting, without looking away to its card.
//! One per column of cards, over the side of the map next to it.

use dioxus::prelude::*;

use baras_types::ReplayEntityKind;

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use super::loaded::Role;
use crate::components::PlayerName;
use crate::components::ability_icon::AbilityIcon;
use crate::components::class_icons::get_class_icon;

#[component]
pub(super) fn FocusCard(on_left: bool) -> Element {
    let state = use_context::<ReplayState>();
    let (time, highlight, maps) = (state.time, state.highlight, state.maps);
    // Recomputed every tick, re-rendered only when something shown changed
    let focus = use_memo({
        let state = state.clone();
        move || {
            let picks = highlight();
            let id = if on_left { picks.left } else { picks.right }?;
            let index = state.loaded.data.entities.iter().position(|e| e.id == id)?;
            let entity = &state.loaded.data.entities[index];
            let view = state
                .loaded
                .card(entity, time(), &picks, &maps.read(), (state.shown_map)(), &state.phases);
            // How far the entity highlighted in the other column is
            let other = if on_left { picks.right } else { picks.left }
                .and_then(|id| state.loaded.data.entities.iter().position(|e| e.id == id))
                .and_then(|i| Some((i, state.loaded.gap(entity, &state.loaded.data.entities[i], time())?)));
            Some((index, view, other))
        }
    });
    let Some((index, view, other)) = focus() else {
        return rsx! {};
    };
    let entities = &state.loaded.data.entities;
    let entity = &entities[index];
    let icon = |name: Option<&str>| name.and_then(get_class_icon).copied();
    let tag = if entity.is_boss {
        "BOSS"
    } else if entity.kind == ReplayEntityKind::Npc {
        "NPC"
    } else {
        Role::of(entity).label()
    };
    let pct = if view.max_hp > 0 {
        view.hp as f32 * 100.0 / view.max_hp as f32
    } else {
        0.0
    };
    let target = view.target.map(|i| &entities[i]);
    let (which, side) = if on_left {
        (FloatBox::FocusLeft, "left")
    } else {
        (FloatBox::FocusRight, "right")
    };

    rsx! {
        Floating {
            which,
            class: if view.dead { "replay-focus {side} dead" } else { "replay-focus {side}" },
            div { class: "replay-focus-who",
                if let Some(src) = icon(entity.class_icon.as_deref()) {
                    img { class: "class-icon", src, alt: "" }
                }
                span { class: "replay-focus-name",
                    PlayerName { name: entity.name.clone() }
                }
                span { class: "replay-card-tag", "{tag}" }
            }
            div { class: "replay-focus-health",
                div { class: "replay-hp replay-focus-hp",
                    div { class: "replay-hp-fill", style: "width: {pct:.1}%" }
                }
                span { class: "replay-focus-value",
                    if view.dead { "Dead" } else { "{pct:.0}%" }
                }
            }
            if let Some(target) = target {
                div { class: "replay-focus-row",
                    span { class: "replay-focus-label", "Target" }
                    span { class: "replay-focus-item",
                        if let Some(src) = icon(target.class_icon.as_deref()) {
                            img { class: "class-icon", src, alt: "" }
                        }
                        span { class: "replay-focus-name",
                            PlayerName { name: target.name.clone() }
                        }
                    }
                    if let Some(meters) = view.target_distance {
                        span { class: "replay-focus-value", "{meters:.1} m" }
                    }
                }
            }
            if let Some(cast) = &view.cast {
                div { class: "replay-focus-row",
                    span { class: "replay-focus-label", "Cast" }
                    span { class: "replay-focus-item",
                        AbilityIcon { ability_id: cast.ability_id, size: 16 }
                        span { class: "replay-focus-name", "{cast.name}" }
                    }
                    span { class: "replay-focus-value",
                        if cast.interrupted { "interrupted" } else { "{cast.pct}%" }
                    }
                }
            } else if let Some((ability_id, name, ago)) = &view.last_ability {
                div { class: "replay-focus-row replay-cast-last",
                    span { class: "replay-focus-label", "Last" }
                    span { class: "replay-focus-item",
                        AbilityIcon { ability_id: *ability_id, size: 16 }
                        span { class: "replay-focus-name", "{name}" }
                    }
                    if *ago >= super::entity_card::AGE_SHOWN_SECS {
                        span { class: "replay-focus-value", "{ago}s ago" }
                    }
                }
            }
            if let Some((other, meters)) = other {
                div {
                    class: "replay-focus-row",
                    title: "Distance to the other highlighted entity, edge to edge",
                    span { class: "replay-focus-label", "Gap" }
                    span { class: "replay-focus-item",
                        span { class: "replay-focus-name",
                            PlayerName { name: entities[other].name.clone() }
                        }
                    }
                    span { class: "replay-focus-value", "{meters:.1} m" }
                }
            }
        }
    }
}
