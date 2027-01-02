use dioxus::prelude::*;

use crate::shortcuts::key_text;
use crate::types::{MainTab, Ui};

/// One destination: tab, icon class, label, tooltip
pub type NavItem = (MainTab, &'static str, &'static str, &'static str);
/// Runs a callback instead of switching tabs: icon class, label, tooltip, handler
pub type NavAction = (&'static str, String, &'static str, EventHandler<()>);

#[component]
pub fn NavMenu(
    label: &'static str,
    icon: &'static str,
    items: Vec<NavItem>,
    #[props(default)] actions: Vec<NavAction>,
    /// Drop the group name when none of its views is open (the icon says it)
    #[props(default)]
    icon_only: bool,
    /// Styles the button with this class instead of as a nav tab; it gets ` active` while open
    #[props(default)]
    button_class: Option<&'static str>,
    #[props(default)] align_right: bool,
    state: Ui,
) -> Element {
    let mut open = use_signal(|| false);
    // Last destination picked from this menu: one click on the button goes
    // straight back to it; the list is for switching
    // An actions-only menu (no destinations) just opens its list
    let mut last = use_signal(|| items.first().map(|(t, ..)| *t));
    let tabs: Vec<MainTab> = items.iter().map(|(t, ..)| *t).collect();
    use_effect(move || {
        let t = state.read().active_tab;
        if tabs.contains(&t) {
            last.set(Some(t));
        }
    });
    let active_tab = state.read().active_tab;
    let current = items.iter().find(|(t, ..)| *t == active_tab);
    let (btn_icon, btn_label) = current.map_or((icon, label), |(_, i, l, _)| (*i, *l));
    let in_menu = current.is_some();
    let last_tab = *last.read();
    let last_label = items
        .iter()
        .find(|(t, ..)| Some(*t) == last_tab)
        .map_or(label, |(_, _, l, _)| *l);
    let has_items = !items.is_empty();
    let btn_class = match button_class {
        Some(class) if *open.read() => format!("{class} active"),
        Some(class) => class.to_string(),
        None if in_menu => "tab-btn active".to_string(),
        None => "tab-btn".to_string(),
    };

    rsx! {
        div { class: "nav-menu",
            button {
                class: "{btn_class}",
                title: if in_menu || !has_items { "{label}" } else { "{last_label} · use the arrow for the other views" },
                onclick: move |_| match *last.read() {
                    Some(t) if !in_menu => state.write().active_tab = t,
                    _ => open.toggle(),
                },
                i { class: "{btn_icon}" }
                if in_menu || !icon_only {
                    span { class: "tab-label", " {btn_label}" }
                }
                if has_items {
                    span {
                        class: "nav-menu-caret",
                        title: "{label}",
                        onclick: move |e| {
                            e.stop_propagation();
                            open.toggle();
                        },
                        i { class: "fa-solid fa-chevron-down" }
                    }
                }
            }
            if *open.read() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                div { class: if align_right { "nav-menu-list align-right" } else { "nav-menu-list" },
                    for (tab, i, l, t) in items.iter().copied() {
                        button {
                            class: if tab == active_tab { "nav-menu-item active" } else { "nav-menu-item" },
                            title: "{t}",
                            onclick: move |_| {
                                state.write().active_tab = tab;
                                open.set(false);
                            },
                            i { class: "{i}" }
                            " {l}"
                        }
                    }
                    if !actions.is_empty() {
                        if has_items {
                            div { class: "nav-menu-divider" }
                        }
                        for (i, l, t, on_pick) in actions.iter().cloned() {
                            button {
                                class: "nav-menu-item",
                                title: key_text(t),
                                onclick: move |_| {
                                    on_pick.call(());
                                    open.set(false);
                                },
                                i { class: "{i}" }
                                " {l}"
                            }
                        }
                    }
                }
            }
        }
    }
}
