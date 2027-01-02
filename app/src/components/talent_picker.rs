use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use baras_types::{BuildPicks, InstanceKind, Talent};
use dioxus::prelude::*;

use super::effect_kit::{KitBuild, is_changed_by};
use super::modal::Modal;
use crate::api;
use crate::types::EffectListItem;

// None caches a missing icon so it isn't re-fetched
thread_local! {
    static ICONS: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

fn get_cached(icon: &str) -> Option<Option<String>> {
    ICONS.with(|m| m.borrow().get(icon).cloned())
}

pub(crate) async fn fetch_icon(icon: &str) -> Option<String> {
    if let Some(cached) = get_cached(icon) {
        return cached;
    }
    let url = api::get_icon_by_name(icon).await;
    ICONS.with(|m| m.borrow_mut().insert(icon.to_string(), url.clone()));
    url
}

#[component]
pub(crate) fn TalentIcon(icon: String, size: u32) -> Element {
    let known = get_cached(&icon);
    let fetched = use_resource(use_reactive!(|icon| async move { fetch_icon(&icon).await }));
    let url = known.or_else(|| fetched.read().clone()).flatten();
    rsx! {
        if let Some(url) = url {
            img { class: "ability-icon", src: "{url}", width: "{size}", height: "{size}", alt: "" }
        } else {
            div { class: "ability-icon-placeholder", style: "width: {size}px; height: {size}px;" }
        }
    }
}

/// `effects` are the ones in the list: talents that change one are marked
#[component]
pub(crate) fn TalentPicker(
    kit: KitBuild,
    /// None = the default build
    content: Option<InstanceKind>,
    effects: Vec<EffectListItem>,
    on_pick: EventHandler<BuildPicks>,
    on_close: EventHandler<()>,
) -> Element {
    let Some(tree) = &kit.tree else { return rsx! {} };
    let name = kit.discipline.map_or("", |d| d.name());
    let levels: BTreeSet<u8> = tree.talents.iter().map(|t| t.level).collect();
    let at = |level: u8, column: u8| {
        tree.talents
            .iter()
            .find(|t| t.level == level && t.face(kit.is_republic).column == column)
    };

    rsx! {
        Modal {
            title: content.map_or(format!("{name} Talents"), |c| format!("{name} Talents for {}", c.label())),
            class: "kit-talents",
            close_button: true,
            on_close,
            footer: rsx! {
                button { class: "btn btn-sm btn-primary", onclick: move |_| on_close.call(()), "Done" }
            },
            div { class: "kit-tree",
                for level in levels {
                    span { key: "{level}", class: "kit-level", "{level}" }
                    for column in 1..=3u8 {
                        if let Some(talent) = at(level, column) {
                            {talent_button(&kit, talent, &effects, on_pick)}
                        } else {
                            span {}
                        }
                    }
                }
            }
        }
    }
}

fn talent_button(
    kit: &KitBuild,
    talent: &Talent,
    effects: &[EffectListItem],
    on_pick: EventHandler<BuildPicks>,
) -> Element {
    let face = talent.face(kit.is_republic);
    let is_picked = kit.is_picked(&talent.id);
    let picks = kit.picks_with(talent);
    let changed: Vec<&str> = (effects.iter())
        .filter(|e| is_changed_by(e, &talent.id))
        .map(|e| e.name_for(kit.is_republic))
        .collect();
    let title = if changed.is_empty() {
        face.description.clone()
    } else {
        format!("{}\n\nChanges {}", face.description, changed.join(", "))
    };
    rsx! {
        button {
            class: if is_picked { "kit-talent active" } else { "kit-talent" },
            title,
            "aria-pressed": "{is_picked}",
            onclick: move |_| if !is_picked { on_pick.call(picks.clone()) },
            TalentIcon { icon: face.icon.clone(), size: 28 }
            span { "{face.name}" }
            if !changed.is_empty() {
                span { class: "kit-mark" }
            }
        }
    }
}
