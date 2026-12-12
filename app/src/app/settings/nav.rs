//! The Settings tab's jump list: one entry per section, following the scroll.

use dioxus::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

/// Scrolling container holding every section; sections are positioned against it
pub(super) const PANE_ID: &str = "app-settings-pane";

/// (section id, title) in page order
pub(super) const SECTIONS: [(&str, &str); 12] = [
    ("set-logs", "Log Folder"),
    ("set-general", "General"),
    ("set-look", "Appearance"),
    ("set-keys", "Hotkeys"),
    ("set-audio", "Audio"),
    ("set-timers", "Boss Timers"),
    ("set-stats", "Statistics"),
    ("set-cleanup", "Log Management"),
    ("set-parsely", "Parsely"),
    ("set-stream", "Streaming"),
    ("set-ocr", "Name Recognition"),
    ("set-env", "Game Environment"),
];

/// Room above a section once jumped to, and the slack for counting it as reached
const TOP_GAP: i32 = 16;

fn element(id: &str) -> Option<HtmlElement> {
    web_sys::window()?.document()?.get_element_by_id(id)?.dyn_into().ok()
}

/// The last section that has scrolled to the top of the pane
pub(super) fn active_section() -> Option<&'static str> {
    let top = element(PANE_ID)?.scroll_top() + TOP_GAP * 2;
    SECTIONS
        .iter()
        .filter_map(|(id, _)| Some((*id, element(id)?.offset_top())))
        .take_while(|(_, offset)| *offset <= top)
        .last()
        .map(|(id, _)| id)
        .or(Some(SECTIONS[0].0))
}

#[component]
pub(super) fn JumpNav(active: Signal<&'static str>) -> Element {
    rsx! {
        nav { class: "app-settings-nav",
            for (id, title) in SECTIONS {
                button {
                    key: "{id}",
                    class: if active() == id { "active" },
                    onclick: move |_| {
                        if let Some(pane) = element(PANE_ID)
                            && let Some(section) = element(id)
                        {
                            pane.set_scroll_top(section.offset_top() - TOP_GAP);
                            active.set(id);
                        }
                    },
                    "{title}"
                }
            }
        }
    }
}
