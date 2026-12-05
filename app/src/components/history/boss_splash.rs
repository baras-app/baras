//! Boss Statistics landing page: every operation, in release order, with its
//! bosses and the pulls stored for each per difficulty. Lairs share one card.
//! A boss opens its statistics; a difficulty count opens them filtered to it.

use std::collections::HashSet;

use dioxus::prelude::*;

use baras_types::history::{BossNode, PullFilter, TIERS};

/// Column heads, in `TIERS` order
const TIER_HEADS: [(&str, &str); 3] = [("SM", "sm"), ("VM", "vm"), ("MM", "mm")];

#[component]
pub(super) fn BossSplash(
    bosses: Vec<BossNode>,
    selected: Signal<Option<(String, String)>>,
    expanded: Signal<HashSet<String>>,
    filter: Signal<PullFilter>,
) -> Element {
    // Operations by release; unknown areas last (stable sort keeps name order)
    let mut ops = super::overview::group_by_operation(bosses.iter().filter(|n| n.is_operation && !n.is_lair));
    ops.sort_by_key(|(_, nodes)| nodes[0].release.unwrap_or(u16::MAX));
    // Lairs hold one boss each: one card for all of them, by release
    let mut lairs: Vec<&BossNode> = bosses.iter().filter(|n| n.is_lair).collect();
    lairs.sort_by_key(|n| n.release.unwrap_or(u16::MAX));
    if !lairs.is_empty() {
        ops.push(("Lair Bosses", lairs));
    }
    let mut open = move |key: &(String, String), tier: Option<&str>| {
        if let Some(t) = tier {
            filter.write().tier = t.to_string();
        }
        expanded.write().insert(key.0.clone());
        selected.set(Some(key.clone()));
    };
    rsx! {
        div { class: "boss-splash",
            if ops.is_empty() {
                div { class: "panel-placeholder",
                    i { class: "fa-solid fa-clock-rotate-left" }
                    p { "No operation pulls recorded." }
                    p { class: "hint", "Pick a boss in the sidebar, or widen the filters." }
                }
            }
            for (op, nodes) in ops {
                div { key: "{op}", class: "boss-splash-op",
                    div { class: "boss-splash-row boss-splash-head",
                        span { class: "boss-splash-name", title: "{op}",
                            // Lairs keep the card title; an operation shows its own name over the area's
                            if nodes[0].is_lair { "{op}" } else { {nodes[0].operation_name.as_deref().unwrap_or(op)} }
                        }
                        for (head, class) in TIER_HEADS {
                            span { class: "boss-splash-tier {class}", "{head}" }
                        }
                    }
                    for node in nodes {
                        {
                            let key = (node.operation.clone(), node.boss.clone());
                            let boss_key = key.clone();
                            rsx! {
                                div { key: "{node.boss}", class: "boss-splash-row",
                                    button {
                                        class: "boss-splash-boss",
                                        title: "{node.operation} · {node.pulls} pulls",
                                        onclick: move |_| open(&boss_key, None),
                                        "{node.boss}"
                                    }
                                    for (i, n) in node.tier_pulls.into_iter().enumerate() {
                                        {
                                            let key = key.clone();
                                            let tier = TIERS[i];
                                            rsx! {
                                                button {
                                                    class: "boss-splash-count {TIER_HEADS[i].1}",
                                                    disabled: n == 0,
                                                    title: "Open {node.boss} filtered to {tier}",
                                                    onclick: move |_| open(&key, Some(tier)),
                                                    if n > 0 { "{n}" } else { "–" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
