//! Escape is DOM-driven so dialogs need no registration: it clicks the
//! topmost backdrop (or its own `data-esc-close` button, for one that ignores
//! clicks), else the last open drawer's `data-esc-close` button. Letter keys click the visible element tagged
//! `data-shortcut="<key>"` (also `space`, `arrowleft`, `arrowright`), so buttons own their actions. Up/Down step through
//! the Analysis encounter list and digits pick its view tab. Shortcuts are
//! ignored while typing, with a modifier held, or inside a
//! `data-no-shortcuts` element (hotkey capture). The exceptions are Ctrl+S,
//! which clicks the open editor form's `data-shortcut-save` button from
//! anywhere, including its own fields, Ctrl+[ / Ctrl+], which step
//! through the dark or light color themes, and Ctrl+\, which switches between them.
//! On macOS Cmd does the same as Ctrl.

use dioxus::prelude::*;
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{Document, HtmlElement, KeyboardEvent};

use crate::app::helpers::{is_linux, is_macos};
use crate::state::UiSessionStateStoreExt;
use crate::theme::{KeyStep, ThemeCtl};
use crate::types::{MainTab, Ui};

/// Click-to-dismiss layers, which always sit above drawers
const BACKDROPS: &str = ".modal-overlay, .nav-menu-backdrop, .context-menu-backdrop";
const DRAWER_CLOSE: &str = "[data-esc-close]";

const SAVE: &str = "[data-shortcut-save]";
const ENCOUNTERS: &str = ".data-explorer .sidebar-encounter-item:not(.live-query-item)";
const VIEW_TABS: &str = ".explorer-views .data-tab";

/// `[` / `]` cycle order, matching the header
const TAB_ORDER: [MainTab; 11] = [
    MainTab::DataExplorer,
    MainTab::Overlays,
    MainTab::EncounterBuilder,
    MainTab::Effects,
    MainTab::BossStats,
    MainTab::RaidSummaries,
    MainTab::PvpStats,
    MainTab::DummyStats,
    MainTab::LogManagement,
    MainTab::Characters,
    MainTab::Settings,
];

/// A hint text, written with "Ctrl", for the keyboard in use
pub fn key_text(text: &str) -> String {
    if is_macos() {
        text.replace("Ctrl", "Cmd")
    } else {
        text.to_string()
    }
}

/// A saved global hotkey for display: "Super" is the name every backend parses, not the one on the key
pub fn hotkey_label(hotkey: &str) -> String {
    let name = if is_macos() {
        "Cmd"
    } else if is_linux() {
        "Super"
    } else {
        "Win"
    };
    hotkey.replace("Super", name)
}

pub fn use_app_shortcuts(ui_state: Ui, theme: ThemeCtl) {
    use_hook(move || {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let doc = document.clone();
        let closure = Closure::<dyn Fn(KeyboardEvent)>::new(move |e: KeyboardEvent| {
            let cmd = is_macos() && e.meta_key();
            if e.default_prevented() || (e.meta_key() && !cmd) || e.alt_key() {
                return;
            }
            let target = e.target().and_then(|t| t.dyn_into::<HtmlElement>().ok());
            if e.ctrl_key() || cmd {
                let step = match e.key().as_str() {
                    "[" => Some(KeyStep::Prev),
                    "]" => Some(KeyStep::Next),
                    "\\" => Some(KeyStep::Flip),
                    _ => None,
                };
                if let Some(step) = step {
                    theme.request_step(step);
                    e.prevent_default();
                    return;
                }
                if e.key().eq_ignore_ascii_case("s")
                    && let Some(save) = last_visible(&doc, SAVE)
                {
                    // Leaving the field first commits what was typed into it
                    if let Some(t) = &target {
                        let _ = t.blur();
                    }
                    save.click();
                    e.prevent_default();
                }
                return;
            }
            if let Some(t) = &target
                && t.closest("[data-no-shortcuts]").ok().flatten().is_some()
            {
                return;
            }
            let editing = target.as_ref().is_some_and(is_editable);
            let modal_open = last_visible(&doc, BACKDROPS).is_some();

            match e.key().as_str() {
                // First Escape leaves the field, the next one closes
                "Escape" if editing => {
                    if let Some(t) = &target {
                        let _ = t.blur();
                    }
                }
                "Escape" => {
                    // A backdrop that ignores clicks (keeps its view) closes through its tagged button
                    let el = match last_visible(&doc, BACKDROPS) {
                        Some(b) => b
                            .query_selector(DRAWER_CLOSE)
                            .ok()
                            .flatten()
                            .and_then(|c| c.dyn_into::<HtmlElement>().ok())
                            .unwrap_or(b),
                        None => match last_visible(&doc, DRAWER_CLOSE) {
                            Some(c) => c,
                            None => return,
                        },
                    };
                    el.click();
                }
                _ if editing || modal_open => return,
                key @ ("[" | "]") => {
                    let step = if key == "]" { 1 } else { TAB_ORDER.len() - 1 };
                    let mut tab = ui_state.active_tab();
                    let idx = TAB_ORDER.iter().position(|t| *t == *tab.peek()).unwrap_or(0);
                    tab.set(TAB_ORDER[(idx + step) % TAB_ORDER.len()]);
                }
                key @ ("ArrowUp" | "ArrowDown") => {
                    let rows = visible_all(&doc, ENCOUNTERS);
                    let selected = rows
                        .iter()
                        .position(|el| el.class_name().split_whitespace().any(|c| c == "selected"));
                    let next = match (selected, key) {
                        (Some(i), "ArrowUp") => i.checked_sub(1),
                        (Some(i), _) => Some(i + 1),
                        (None, _) => Some(0),
                    };
                    let Some(el) = next.and_then(|i| rows.get(i)) else {
                        return;
                    };
                    el.click();
                    scroll_into_view_nearest(el);
                }
                key if key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()) => {
                    // 1–9 then 0 for the tenth view
                    let n = key.parse::<usize>().unwrap_or(0);
                    let tabs = visible_all(&doc, VIEW_TABS);
                    let Some(el) = tabs.get(if n == 0 { 9 } else { n - 1 }) else {
                        return;
                    };
                    el.click();
                }
                key @ (" " | "ArrowLeft" | "ArrowRight") => {
                    let name = if key == " " {
                        "space".to_string()
                    } else {
                        key.to_ascii_lowercase()
                    };
                    let Some(el) = last_visible(&doc, &format!("[data-shortcut=\"{name}\"]")) else {
                        return;
                    };
                    el.click();
                }
                key if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphabetic()) => {
                    let selector = format!("[data-shortcut=\"{}\"]", key.to_ascii_lowercase());
                    let Some(el) = last_visible(&doc, &selector) else {
                        return;
                    };
                    el.click();
                }
                _ => return,
            }
            e.prevent_default();
        });
        let _ = document.add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
        closure.forget();
    });
}

fn is_editable(el: &HtmlElement) -> bool {
    matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") || el.is_content_editable()
}

fn visible_all(doc: &Document, selector: &str) -> Vec<HtmlElement> {
    let Ok(nodes) = doc.query_selector_all(selector) else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|i| nodes.item(i)?.dyn_into::<HtmlElement>().ok())
        .filter(|el| el.offset_width() > 0 || el.offset_height() > 0)
        .collect()
}

/// Only scrolls when the row is off-screen
pub(crate) fn scroll_into_view_nearest(el: &HtmlElement) {
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &"block".into(), &"nearest".into());
    if let Ok(f) = js_sys::Reflect::get(el, &"scrollIntoView".into())
        && let Ok(f) = f.dyn_into::<js_sys::Function>()
    {
        let _ = f.call1(el, &opts);
    }
}

/// DOM order ≈ stacking order
fn last_visible(doc: &Document, selector: &str) -> Option<HtmlElement> {
    let nodes = doc.query_selector_all(selector).ok()?;
    (0..nodes.length())
        .rev()
        .filter_map(|i| nodes.item(i)?.dyn_into::<HtmlElement>().ok())
        .find(|el| el.offset_width() > 0 || el.offset_height() > 0)
}
