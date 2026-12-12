//! Tip of the day: one short feature tip per day when the app starts. Progress
//! (shown, dismissed) is `AppConfig::tips`; `DisplaySettings::show_tips` turns them off.
//!
//! Ids are stored in the config: never rename one, and add new tips anywhere
//! (list order is priority). A `Target::anchor` matches a `data-tip` attribute.

use baras_types::TipState;
use dioxus::prelude::*;

use crate::components::SettingsSection;
use crate::types::MainTab;

#[derive(Clone, Copy)]
pub struct TipCtl {
    pub tip: Signal<Option<&'static Tip>>,
    /// `just dev --review-tips`: the card shows on every launch with previous
    /// and next buttons, stays open on its actions and saves nothing
    pub review: Signal<bool>,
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
    overlays(
        "unlock-sample-data",
        "Click **Locked** on the Overlays tab to unlock your overlays: they fill with **sample data** so you can drag and resize them, even out of combat.",
        None,
        None,
    ),
    view(
        "tooltips",
        "Hover over column headers, buttons and settings: most of them have **tooltips** that explain what they show or do.",
        "Overview",
        None,
    ),
    page(
        "timer-sounds",
        "Built-in boss timers ship with **sound off**. Turn a timer's sound on with its speaker button in the Encounter Builder.",
        MainTab::EncounterBuilder,
        None,
    ),
    overlays(
        "overlay-own-style",
        "One overlay can look different from the rest: open its settings with the gear and expand **Style for This Overlay Only** for its own opacity, background, border and font.",
        Some(SettingsSection::Overlays),
        None,
    ),
    overlays(
        "metric-row-text",
        "A meter's **Row Text** decides what shows beside each name. Pick **Custom** to write your own, such as `{total} | {rate} ({pct})`.",
        Some(SettingsSection::Overlays),
        None,
    ),
    overlays(
        "overlay-scale",
        "**Scale** in an overlay's settings sizes its rows and text; resizing the window only changes how much fits. Unlocked overlays also have **- and +** buttons on them.",
        Some(SettingsSection::Overlays),
        None,
    ),
    overlays(
        "overlay-contents",
        "The **Contents** tab in overlay settings shows what each effect, cooldown and timer overlay is set to show, like the revive cooldowns already on **Cooldowns A**.",
        Some(SettingsSection::Contents),
        None,
    ),
    overlays(
        "effect-placement",
        "Where an effect shows is **your choice**: any effect can go on Effects A, B or C, either Cooldowns overlay, the DOT Tracker or Raid Frames, from its **Overlays** field in the Effects tab.",
        Some(SettingsSection::Contents),
        None,
    ),
    overlays(
        "effect-bar-mode",
        "Effects, Cooldowns and DOT Tracker overlays can show **bars** instead of icons: turn on **Bar Mode** in that overlay's settings.",
        None,
        Some("overlay-effects_a"),
    ),
    view(
        "overview-columns",
        "Reorder or choose your own **columns** in the analysis overview: use the column button beside the Name header.",
        "Overview",
        Some("overview-columns"),
    ),
    page(
        "themes",
        "BARAS has **over 25 themes**. **Ctrl+[** and **Ctrl+]** cycle through them from any page, and **Ctrl+\\** switches between dark and light.",
        MainTab::Settings,
        Some("theme"),
    ),
    plain(
        "dynamic-timers",
        "On **dynamic boss timers**, a **~** before the countdown means the time is approximate, and each box before zero is one 1.5s boss GCD the ability can come early by.",
    ),
    page(
        "alacrity",
        "Set your **alacrity** in the bolt menu of the status row: BARAS uses it to shorten cooldowns, procs, HOTs and DOTs to match the game.",
        MainTab::Overlays,
        Some("alacrity"),
    ),
    page(
        "stream-mirror",
        "Streaming? **Overlay Browser Source** in Settings mirrors your overlays to a local web page you can add to OBS as a browser source.",
        MainTab::Settings,
        Some("web-overlay"),
    ),
    plain(
        "alert-countdown",
        "For timers and effects, you can set **Alert On** to **Countdown** to show up to the last 10 seconds as a text countdown on the alerts overlay.",
    ),
    plain(
        "text-templates",
        "A timer's **display text and alert text** in the Encounter Builder can be templated with **{source}**, **{target}** and more. For example, an alert can read \"Grenade on {target}\" with the player's name.",
    ),
    view(
        "log-filter",
        "The **Combat Log filter** understands **AND**, **OR**, **NOT** and parentheses, for example **Kolto AND NOT (Probe OR Shell)**.",
        "Combat Log",
        Some("combat-log-filter"),
    ),
    view(
        "right-click-copy",
        "**Right-click** a Combat Log row to copy its IDs or selected text, or filter to its source or target. Abilities and effects in Usage and Uptime copy their IDs the same way.",
        "Combat Log",
        None,
    ),
    plain(
        "keyboard",
        "In Encounter Analysis, **Up** and **Down** step through the encounter list and the number keys switch views. **Esc** closes the top dialog, **Ctrl+S** saves an open editor.",
    ),
    page(
        "log-management",
        "**Log Management** lists every log on disk, and can archive or clean up old ones based on rules you set.",
        MainTab::LogManagement,
        Some("log-rules-button"),
    ),
    overlays(
        "style-presets",
        "Want to try out a fresh style? Or maybe a familiar one? BARAS has **5 presets** to get you started, including ones inspired by **StarParse** and **Parsec**!",
        Some(SettingsSection::Global),
        Some("style-presets"),
    ),
    overlays(
        "overlay-profiles",
        "**Overlay profiles** save whole layouts, say one for raiding and one for PvP, and can switch on their own by character, instance, group size or role.",
        Some(SettingsSection::Profiles),
        None,
    ),
    overlays(
        "overlay-fps",
        "**Countdown Frame Rate** in the overlay settings sets how often bars and icons redraw: raise it for smoother countdowns, lower it to save CPU.",
        Some(SettingsSection::Behavior),
        None,
    ),
    overlays(
        "bar-lead-in",
        "Too many bars? **Bar Lead-in** in the timer overlay settings can hold each bar back until it has a set number of seconds left.",
        None,
        Some("overlay-timers_a"),
    ),
    plain(
        "timer-preferences",
        "Changing a built-in timer's color, sound or text in the Encounter Builder saves a **preference**, so the timer still updates with the app. Timers with preferences have a gold dot.",
    ),
    page(
        "op-timer",
        "The **operation timer** starts on the first boss pull, or at the banner in the timed runs of R-4 Anomaly, Dxun and Gods, and stops on the final boss kill. The hourglass in the status row starts, pauses or resets it by hand.",
        MainTab::Overlays,
        Some("op-timer"),
    ),
    plain(
        "log-browser-filter",
        "The **log browser** (**L**) filter takes **nim**, **hm**, **sm**, **fp**, **pvp**, **arena**, **warzone** and **dc** besides names and dates. A comma means AND, as in **ToonName,Dxun**.",
    ),
    page(
        "display-options",
        "**Settings > Appearance** has UI scale, row density, fonts and a color vision mode that also recolors overlay text.",
        MainTab::Settings,
        Some("display"),
    ),
    plain(
        "notes-tables",
        "The Notes overlay renders **Markdown tables**: write **| a | b |** rows, with a **|---|** line under the first row to make it a header.",
    ),
    page(
        "run-link",
        "The gate icon beside an operation or flashpoint in the Encounter Analysis sidebar opens that run's **raid summary**: totals for each player over the raid, and a timeline of all pulls.",
        MainTab::DataExplorer,
        Some("run-link"),
    ),
    plain(
        "instance-aware",
        "Wiped on IP or Red? Don't worry. BARAS knows if you **reset the instance** (don't worry it won't tell anyone).",
    ),
    overlays(
        "challenge-sizing",
        "Some fights run several challenges at once. Set **Sized to Fit** and **Max Displayed** in the Challenges overlay settings to **reserve space** for them: cards keep one fixed size instead of stretching, shrinking or getting cut off, and move mode shows how a full overlay will look.",
        None,
        Some("overlay-challenges"),
    ),
    overlays(
        "ev-pylons",
        "In Eternity Vault, the Notes overlay shows the full **pylon keypad solution**.",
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
pub fn pick(state: &TipState, today: &str) -> Option<&'static Tip> {
    if state.last_day == today {
        return None;
    }
    let start = TIPS.iter().position(|t| t.id == state.last_tip).map_or(0, |i| i + 1);
    (0..TIPS.len())
        .map(|k| &TIPS[(start + k) % TIPS.len()])
        .find(|t| !state.dismissed.iter().any(|d| d == t.id))
}

/// The tip after (or before) `id` in list order, wrapping; the first for an unknown id.
/// Review mode steps through every tip with it.
pub fn neighbour(id: &str, forward: bool) -> &'static Tip {
    let n = TIPS.len();
    match TIPS.iter().position(|t| t.id == id) {
        Some(i) if forward => &TIPS[(i + 1) % n],
        Some(i) => &TIPS[(i + n - 1) % n],
        None => &TIPS[0],
    }
}
