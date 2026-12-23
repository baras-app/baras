use std::cell::RefCell;
use std::collections::HashMap;

use dioxus::prelude::*;

use crate::api;

// None caches a missing icon so it isn't re-fetched
thread_local! {
    static ICON_CACHE: RefCell<HashMap<u64, Option<String>>> = RefCell::new(HashMap::new());
}

fn get_cached(ability_id: u64) -> Option<Option<String>> {
    ICON_CACHE.with(|cache| cache.borrow().get(&ability_id).cloned())
}

fn set_cached(ability_id: u64, url: Option<String>) {
    ICON_CACHE.with(|cache| {
        cache.borrow_mut().insert(ability_id, url);
    });
}

#[component]
pub fn AbilityIcon(
    ability_id: i64,
    #[props(default = 20)] size: u32,
    #[props(default = String::new())] fallback: String,
    /// Id tried when `ability_id` has no icon (e.g. an effect's source ability)
    #[props(default)]
    fallback_id: Option<i64>,
) -> Element {
    let (primary_url, primary_loaded) = use_icon_url(Some(ability_id as u64));
    // Only looked up once the primary id came back without an icon
    let fallback_lookup = (primary_loaded() && primary_url().is_none())
        .then_some(fallback_id)
        .flatten();
    let (fallback_url, fallback_loaded) = use_icon_url(fallback_lookup.map(|id| id as u64));
    // A signal is callable but is not an `FnOnce`, so the closure stays
    #[allow(clippy::redundant_closure)]
    let icon_url = move || primary_url().or_else(|| fallback_url());
    let loaded = move || primary_loaded() && fallback_loaded();

    rsx! {
        if let Some(ref url) = icon_url() {
            img {
                src: "{url}",
                class: "ability-icon",
                width: "{size}",
                height: "{size}",
                alt: ""
            }
        } else if loaded() && !fallback.is_empty() {
            div {
                class: "ability-icon-fallback",
                width: "{size}px",
                height: "{size}px",
                title: "{fallback}",
                "{fallback_initials(&fallback)}"
            }
        } else if !loaded() {
            div {
                class: "ability-icon-placeholder",
                style: "width: {size}px; height: {size}px;",
            }
        }
    }
}

/// None = no icon. For markup built outside the component tree, such as chart tooltips
pub async fn fetch_icon_url(ability_id: u64) -> Option<String> {
    if let Some(cached) = get_cached(ability_id) {
        return cached;
    }
    let result = api::get_icon_preview(ability_id).await;
    set_cached(ability_id, result.clone());
    result
}

pub fn use_icon_url(ability_id: Option<u64>) -> (Signal<Option<String>>, Signal<bool>) {
    let mut icon_url = use_signal(|| None::<String>);
    let mut loaded = use_signal(|| false);

    // use_reactive: a parent re-rendering this slot with a new id (e.g. rotation
    // cycles after a time-range change) must not keep the previous icon
    use_effect(use_reactive!(|ability_id| {
        let Some(id) = ability_id else {
            icon_url.set(None);
            loaded.set(true);
            return;
        };
        if let Some(cached) = get_cached(id) {
            icon_url.set(cached);
            loaded.set(true);
            return;
        }
        icon_url.set(None);
        loaded.set(false);
        spawn(async move {
            icon_url.set(fetch_icon_url(id).await);
            loaded.set(true);
        });
    }));
    (icon_url, loaded)
}

#[component]
pub fn ColorIcon(icon_id: Option<u64>, color: String) -> Element {
    let (icon_url, _) = use_icon_url(icon_id);
    rsx! {
        span { class: "row-color-icon",
            if let Some(url) = icon_url() {
                img { src: "{url}", alt: "", style: "--ring: {color};" }
            } else {
                span { class: "row-color-dot", style: "--dot: {color};" }
            }
        }
    }
}

fn fallback_initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

thread_local! {
    static NAMED_CACHE: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

/// Icon by game file name (talents), falling back to an ability id, then initials
#[component]
pub fn NamedIcon(
    name: Option<String>,
    fallback_id: Option<i64>,
    label: String,
    #[props(default = 40)] size: u32,
) -> Element {
    let mut url = use_signal(|| None::<String>);
    let mut loaded = use_signal(|| false);
    use_effect(use_reactive!(|name, fallback_id| {
        let cached = name
            .as_ref()
            .and_then(|n| NAMED_CACHE.with(|c| c.borrow().get(n).cloned()));
        if let Some(hit) = cached.clone().flatten() {
            url.set(Some(hit));
            loaded.set(true);
            return;
        }
        loaded.set(false);
        spawn(async move {
            let mut found = None;
            if let Some(n) = name.clone().filter(|_| cached.is_none()) {
                found = api::get_icon_by_name(&n).await;
                NAMED_CACHE.with(|c| c.borrow_mut().insert(n, found.clone()));
            }
            if found.is_none()
                && let Some(id) = fallback_id
            {
                found = fetch_icon_url(id as u64).await;
            }
            url.set(found);
            loaded.set(true);
        });
    }));
    rsx! {
        if let Some(src) = url() {
            img { class: "ability-icon", src: "{src}", width: "{size}", height: "{size}", alt: "" }
        } else if loaded() {
            div {
                class: "ability-icon-fallback",
                style: "width: {size}px; height: {size}px;",
                "{fallback_initials(&label)}"
            }
        } else {
            div { class: "ability-icon-placeholder", style: "width: {size}px; height: {size}px;" }
        }
    }
}
