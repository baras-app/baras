//! Tip of the day: one short feature tip per day when the app starts. Progress
//! (shown, dismissed) is `AppConfig::tips`; `DisplaySettings::show_tips` turns them off.
//!
//! Ids are stored in the config: never rename one, and add new tips anywhere
//! (list order is priority). A `Target::anchor` matches a `data-tip` attribute.

use baras_types::TipState;
use dioxus::prelude::*;

use crate::components::SettingsSection;
use crate::types::MainTab;

/// The card's tip, shared with Settings for the dev build's sticky mode
#[derive(Clone, Copy)]
pub struct TipCtl {
    pub tip: Signal<Option<&'static Tip>>,
    /// Dev builds: the card stays open on Show me and Don't show again (which
    /// then saves nothing), to walk through every tip without restarting
    pub sticky: Signal<bool>,
}

pub struct Target {
    pub tab: MainTab,
    /// Encounter Analysis view tab to click, by its label (`data-view`). Needs an
    /// encounter selected, so Show me is offered only while one is
    pub view: Option<&'static str>,
    /// Overlay settings panel section to open (Overlays tab)
    pub section: Option<SettingsSection>,
    /// `data-tip` value of the element to scroll to and highlight
    pub anchor: Option<&'static str>,
}

pub struct Tip {
    pub id: &'static str,
    pub text: &'static str,
    /// None: the text says where to look (no page to show without something open)
    pub target: Option<Target>,
}

const fn page(id: &'static str, text: &'static str, tab: MainTab, anchor: Option<&'static str>) -> Tip {
    let target = Target {
        tab,
        view: None,
        section: None,
        anchor,
    };
    Tip {
        id,
        text,
        target: Some(target),
    }
}

const fn view(id: &'static str, text: &'static str, view: &'static str, anchor: Option<&'static str>) -> Tip {
    let target = Target {
        tab: MainTab::DataExplorer,
        view: Some(view),
        section: None,
        anchor,
    };
    Tip {
        id,
        text,
        target: Some(target),
    }
}

const fn overlays(
    id: &'static str,
    text: &'static str,
    section: Option<SettingsSection>,
    anchor: Option<&'static str>,
) -> Tip {
    let target = Target {
        tab: MainTab::Overlays,
        view: None,
        section,
        anchor,
    };
    Tip {
        id,
        text,
        target: Some(target),
    }
}

const fn plain(id: &'static str, text: &'static str) -> Tip {
    Tip { id, text, target: None }
}

pub const TIPS: &[Tip] = &[
    view(
        "overview-columns",
        "The Overview's columns are yours to choose and reorder: use the column button beside the Name header.",
        "Overview",
        Some("overview-columns"),
    ),
    page(
        "themes",
        "BARAS has over 25 themes. Ctrl+[ and Ctrl+] cycle through them from any page, and Ctrl+\\ switches between dark and light.",
        MainTab::Settings,
        Some("theme"),
    ),
    page(
        "stream-mirror",
        "Streaming? Overlay Streaming Source mirrors your overlays to a local web page you can add to OBS as a browser source.",
        MainTab::Settings,
        Some("web-overlay"),
    ),
    plain(
        "alert-countdown",
        "In the Encounter Builder, set a timer's Alert On to Countdown and its alert counts down the last few seconds on screen, to one decimal.",
    ),
    plain(
        "text-templates",
        "A timer's display text and alert text in the Encounter Builder take {source} and {target}, so a bar can read \"Grenade on {target}\" with the player's name.",
    ),
    view(
        "log-filter",
        "The Combat Log filter understands AND, OR, NOT and parentheses, for example Kolto AND NOT (Probe OR Shell).",
        "Combat Log",
        Some("combat-log-filter"),
    ),
    view(
        "right-click-copy",
        "Right-click a Combat Log row to copy its IDs or selected text, or filter to its source or target. Abilities and effects in Usage and Uptime copy their IDs the same way.",
        "Combat Log",
        None,
    ),
    view(
        "tooltips",
        "Hover over column headers, buttons and settings: most of them explain what they show or do.",
        "Overview",
        None,
    ),
    plain(
        "keyboard",
        "In Encounter Analysis, Up and Down step through the encounter list and the number keys switch views. Esc closes the top dialog, Ctrl+S saves an open editor.",
    ),
    page(
        "log-management",
        "Log Management lists every log you have, and can archive or clean up old ones for you on rules you set.",
        MainTab::LogManagement,
        Some("log-rules-button"),
    ),
    overlays(
        "overlay-profiles",
        "Overlay profiles save whole layouts, say one for raiding and one for PvP, and can switch on their own by character, instance, group size or role.",
        Some(SettingsSection::Profiles),
        None,
    ),
    overlays(
        "overlay-fps",
        "Countdown Frame Rate in the overlay settings sets how often bars and icons redraw: raise it for smoother countdowns, lower it to save CPU.",
        Some(SettingsSection::Global),
        None,
    ),
    overlays(
        "ev-pylons",
        "In Eternity Vault, the Notes overlay shows the full pylon keypad solution.",
        None,
        Some("overlay-notes"),
    ),
];

/// Local date as `YYYY-MM-DD`
pub fn today() -> String {
    let d = js_sys::Date::new_0();
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

/// The tip to show today: none if one was already shown today or every tip is
/// dismissed; otherwise the next undismissed one after the last shown, wrapping
/// (Dev builds show one on every launch, dismissed or not, to review the list.)
pub fn pick(state: &TipState, today: &str) -> Option<&'static Tip> {
    if cfg!(debug_assertions) {
        return Some(neighbour(state.last_tip.as_str(), true));
    }
    if state.last_day == today {
        return None;
    }
    let start = TIPS.iter().position(|t| t.id == state.last_tip).map_or(0, |i| i + 1);
    (0..TIPS.len())
        .map(|k| &TIPS[(start + k) % TIPS.len()])
        .find(|t| !state.dismissed.iter().any(|d| d == t.id))
}

/// The tip after (or before) `id` in list order, wrapping; the first for an unknown id.
/// The dev build's card steps through every tip with it.
pub fn neighbour(id: &str, forward: bool) -> &'static Tip {
    let n = TIPS.len();
    match TIPS.iter().position(|t| t.id == id) {
        Some(i) if forward => &TIPS[(i + 1) % n],
        Some(i) => &TIPS[(i + n - 1) % n],
        None => &TIPS[0],
    }
}
