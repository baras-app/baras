//! What feeds each routable overlay: the Contents tab, and the same summary at the
//! top of that overlay's own settings

use dioxus::prelude::*;

use crate::api;
use crate::types::{DisplayTarget, EffectListItem, MainTab, UiSessionState};
use baras_types::{TimerOverlayCounts, TimerTargetCount};

/// Effect names listed before the rest collapse into "+N"
const NAMES_SHOWN: usize = 3;

/// Routable overlays in page order: (label, settings key, effect target or None for timers)
const ROUTABLE: &[(&str, &str, Option<DisplayTarget>)] = &[
    ("Raid Frames", "raid", Some(DisplayTarget::RaidFrames)),
    ("Timers A", "timers_a", None),
    ("Timers B", "timers_b", None),
    ("Effects A", "effects_a", Some(DisplayTarget::EffectsA)),
    ("Effects B", "effects_b", Some(DisplayTarget::EffectsB)),
    ("Effects C", "effects_c", Some(DisplayTarget::EffectsC)),
    ("Cooldowns A", "cooldowns", Some(DisplayTarget::Cooldowns)),
    ("Cooldowns B", "cooldowns_b", Some(DisplayTarget::CooldownsB)),
    ("DOT Tracker", "dot_tracker", Some(DisplayTarget::DotTracker)),
];

#[derive(Clone, PartialEq, Default)]
struct Contents {
    effects: Vec<EffectListItem>,
    timers: TimerOverlayCounts,
}

/// Fetched again on each return to the Overlays page: the links lead away to change what feeds them
fn use_contents(ui_state: Signal<UiSessionState>) -> Resource<Option<Contents>> {
    let on_page = use_memo(move || ui_state.read().active_tab == MainTab::Overlays);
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
    key.starts_with("timers_")
}

/// One line saying what shows on `key`; None for overlays nothing is routed to
fn summary(key: &str, c: &Contents) -> Option<String> {
    let (_, _, target) = ROUTABLE.iter().find(|(_, k, _)| *k == key)?;
    let Some(target) = target else {
        let TimerTargetCount { timers, bosses } = if key == "timers_b" {
            &c.timers.timers_b
        } else {
            &c.timers.timers_a
        };
        return Some(match (timers, bosses) {
            (0, _) => "Nothing assigned".to_string(),
            (t, b) => format!("{t} {} · {b} {}", plural(*t, "timer"), plural(*b, "boss")),
        });
    };
    let mut names: Vec<&str> = c
        .effects
        .iter()
        .filter(|e| e.enabled && e.display_targets.contains(target))
        .map(|e| e.name.as_str())
        .collect();
    if names.is_empty() {
        return Some("Nothing assigned".to_string());
    }
    names.sort_unstable();
    names.dedup();
    let rest = names.len().saturating_sub(NAMES_SHOWN);
    let shown = names[..names.len().min(NAMES_SHOWN)].join(", ");
    Some(if rest > 0 { format!("{shown} +{rest}") } else { shown })
}

fn plural(n: usize, word: &str) -> String {
    match (n, word) {
        (1, w) => w.to_string(),
        (_, "boss") => "bosses".to_string(),
        (_, w) => format!("{w}s"),
    }
}

/// Inline link to the Effects or Timers page
#[component]
fn PageLink(ui_state: Signal<UiSessionState>, timers: bool, text: &'static str) -> Element {
    let tab = if timers {
        MainTab::EncounterBuilder
    } else {
        MainTab::Effects
    };
    rsx! {
        span { class: "settings-link", onclick: move |_| ui_state.write().active_tab = tab, "{text}" }
    }
}

#[component]
pub(super) fn ContentsTab(ui_state: Signal<UiSessionState>) -> Element {
    let contents = use_contents(ui_state);
    let loaded = contents.read().clone().flatten();

    rsx! {
        div { class: "settings-section contents-tab",
            p { class: "hint",
                "What shows where is your choice: pick an effect's Overlays in the "
                PageLink { ui_state, timers: false, text: "Effects tab" }
                ", or a timer's in the "
                PageLink { ui_state, timers: true, text: "Timers tab" }
                "."
            }
            match loaded {
                None => rsx! { p { class: "hint-subtle", "Loading..." } },
                Some(c) => rsx! {
                    for (label, key, _) in ROUTABLE {
                        div { key: "{key}", class: "setting-row contents-row",
                            span { class: "contents-label", "{label}" }
                            span { class: "contents-summary", {summary(key, &c).unwrap_or_default()} }
                        }
                    }
                },
            }
        }
    }
}

/// "Shows: ..." under an overlay's settings heading; nothing for overlays that aren't routable
#[component]
pub(super) fn ContentsLine(tab_key: String, ui_state: Signal<UiSessionState>) -> Element {
    let contents = use_contents(ui_state);
    let Some(text) = contents
        .read()
        .as_ref()
        .and_then(|c| c.as_ref())
        .and_then(|c| summary(&tab_key, c))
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
            "Shows: {text} · "
            PageLink { ui_state, timers, text: link }
        }
    }
}
