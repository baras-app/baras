use dioxus::prelude::*;

use crate::api;
use crate::state::UiSessionStateStoreExt;
use crate::types::{DisplayTarget, EffectListItem, MainTab, OverlayType, Ui};
use baras_types::{TimerOverlayCounts, TimerTargetCount};

const NAMES_SHOWN: usize = 3;

/// Page order; effect target None for timers
const ROUTABLE: &[(OverlayType, Option<DisplayTarget>)] = &[
    (OverlayType::Raid, Some(DisplayTarget::RaidFrames)),
    (OverlayType::TimersA, None),
    (OverlayType::TimersB, None),
    (OverlayType::EffectsA, Some(DisplayTarget::EffectsA)),
    (OverlayType::EffectsB, Some(DisplayTarget::EffectsB)),
    (OverlayType::EffectsC, Some(DisplayTarget::EffectsC)),
    (OverlayType::Cooldowns, Some(DisplayTarget::Cooldowns)),
    (OverlayType::CooldownsB, Some(DisplayTarget::CooldownsB)),
    (OverlayType::DotTracker, Some(DisplayTarget::DotTracker)),
];

/// Bosses with a priority board: fixed in the boss models, nothing to edit
const BOSS_PRIORITY_SHOWS: &str = "Propagator Core XR-53 and Kell Dragon (Styrak), veteran and master";

const FOCUS_TIMERS_SHOWS: &str = "Every timer about to run out, except those turned off in the Encounter Builder";

#[derive(Clone, PartialEq, Default)]
struct Contents {
    effects: Vec<EffectListItem>,
    timers: TimerOverlayCounts,
}

/// Fetched again on each return to the Overlays page: the links lead away to change what feeds them
fn use_contents(ui_state: Ui) -> Resource<Option<Contents>> {
    let on_page = use_memo(move || *ui_state.active_tab().read() == MainTab::Overlays);
    use_resource(move || async move {
        if !on_page() {
            return None;
        }
        let (effects, timers) =
            futures_util::future::join(api::get_effect_definitions(), api::get_timer_overlay_counts()).await;
        Some(Contents {
            effects: effects.unwrap_or_default(),
            timers: timers.unwrap_or_default(),
        })
    })
}

fn is_timer_key(key: &str) -> bool {
    matches!(key, "timers_a" | "timers_b")
}

/// Effect names cut to the first few unless `all`, with how many were cut; None for overlays nothing is routed to
fn summary(key: &str, c: &Contents, all: bool) -> Option<(String, usize)> {
    let (_, target) = ROUTABLE.iter().find(|(kind, _)| kind.config_key() == key)?;
    let Some(target) = target else {
        let TimerTargetCount { timers, bosses } = if key == "timers_b" {
            &c.timers.timers_b
        } else {
            &c.timers.timers_a
        };
        return Some(match (timers, bosses) {
            (0, _) => ("Nothing assigned".to_string(), 0),
            (t, b) => (format!("{t} {} · {b} {}", plural(*t, "timer"), plural(*b, "boss")), 0),
        });
    };
    let mut names: Vec<&str> = c
        .effects
        .iter()
        .filter(|e| e.enabled && e.display_targets.contains(target))
        .map(|e| e.name.as_str())
        .collect();
    if names.is_empty() {
        return Some(("Nothing assigned".to_string(), 0));
    }
    names.sort_unstable();
    names.dedup();
    let shown = if all { names.len() } else { names.len().min(NAMES_SHOWN) };
    Some((names[..shown].join(", "), names.len() - shown))
}

fn plural(n: usize, word: &str) -> String {
    match (n, word) {
        (1, w) => w.to_string(),
        (_, "boss") => "bosses".to_string(),
        (_, w) => format!("{w}s"),
    }
}

#[component]
fn PageLink(ui_state: Ui, timers: bool, text: &'static str) -> Element {
    let tab = if timers {
        MainTab::EncounterBuilder
    } else {
        MainTab::Effects
    };
    rsx! {
        span { class: "settings-link", onclick: move |_| ui_state.active_tab().set(tab), "{text}" }
    }
}

#[component]
pub(super) fn ContentsTab(ui_state: Ui) -> Element {
    let contents = use_contents(ui_state);
    let loaded = contents.read().clone().flatten();
    let mut expanded = use_signal(std::collections::HashSet::<&'static str>::new);

    rsx! {
        div { class: "settings-section contents-tab",
            p { class: "hint",
                "Change these in the "
                PageLink { ui_state, timers: false, text: "Effects tab" }
                " or "
                PageLink { ui_state, timers: true, text: "Timers tab" }
                "."
            }
            match loaded {
                None => rsx! { p { class: "hint-subtle", "Loading…" } },
                Some(c) => rsx! {
                    for (kind, _) in ROUTABLE {
                        {
                            let (label, key) = (kind.label(), kind.config_key());
                            let open = expanded.read().contains(key);
                            let (text, hidden) = summary(key, &c, open).unwrap_or_default();
                            let toggles = open || hidden > 0;
                            rsx! {
                                div {
                                    key: "{key}",
                                    class: if toggles { "setting-row contents-row contents-row-toggle" } else { "setting-row contents-row" },
                                    title: if toggles { if open { "Show fewer" } else { "Show all" } } else { "" },
                                    onclick: move |_| if toggles {
                                        let mut set = expanded.write();
                                        if !set.remove(key) { set.insert(key); }
                                    },
                                    span { class: "contents-label", "{label}" }
                                    span { class: "contents-summary",
                                        "{text}"
                                        if hidden > 0 { span { class: "contents-more", " +{hidden} more" } }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "setting-row contents-row",
                        span { class: "contents-label", "Focus Timers" }
                        span { class: "contents-summary", "{FOCUS_TIMERS_SHOWS}" }
                    }
                    div { class: "setting-row contents-row",
                        span { class: "contents-label", "Boss Priority" }
                        span { class: "contents-summary", "{BOSS_PRIORITY_SHOWS}" }
                    }
                },
            }
        }
    }
}

#[component]
pub(super) fn ContentsLine(tab_key: String, ui_state: Ui) -> Element {
    let contents = use_contents(ui_state);
    if tab_key == "boss_priority" {
        return rsx! {
            p { class: "hint contents-line", "Shows: {BOSS_PRIORITY_SHOWS}" }
        };
    }
    if tab_key == "timers_focus" {
        return rsx! {
            p { class: "hint contents-line",
                "Shows: {FOCUS_TIMERS_SHOWS} · "
                PageLink { ui_state, timers: true, text: "Edit in Timers tab" }
            }
        };
    }
    let Some((text, hidden)) = contents
        .read()
        .as_ref()
        .and_then(|c| c.as_ref())
        .and_then(|c| summary(&tab_key, c, false))
    else {
        return rsx! {};
    };
    let timers = is_timer_key(&tab_key);
    let link = if timers {
        "Edit in Timers tab"
    } else {
        "Edit in Effects tab"
    };
    rsx! {
        p { class: "hint contents-line",
            "Shows: {text}"
            if hidden > 0 { " +{hidden} more" }
            " · "
            PageLink { ui_state, timers, text: link }
        }
    }
}
