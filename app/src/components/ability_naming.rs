//! Ability naming toggle (as logged / Republic / Imperial), shown in the
//! top-right of the Data Explorer views that list abilities.

use dioxus::prelude::*;

use crate::components::mirror_names::ABILITY_NAMING;
use crate::types::AbilityNaming;

// The 64px emblems resampled to 36px: WebKit's own 4x downscale to the button size is jagged
static ICON_REPUBLIC: Asset = asset!("/assets/icons/faction/republic-36.png");
static ICON_EMPIRE: Asset = asset!("/assets/icons/faction/empire-36.png");

/// Naming, the emblem that stands for it (none: "Log"), tooltip
const NAMINGS: [(AbilityNaming, Option<&Asset>, &str); 3] = [
    (AbilityNaming::AsLogged, None, "Ability names as they appear in the log"),
    (
        AbilityNaming::Republic,
        Some(&ICON_REPUBLIC),
        "Class abilities with Republic names",
    ),
    (
        AbilityNaming::Imperial,
        Some(&ICON_EMPIRE),
        "Class abilities with Imperial names",
    ),
];

#[component]
pub fn AbilityNamingPills() -> Element {
    let naming = *ABILITY_NAMING.read();
    rsx! {
        div { class: "filter-pills ml-auto", title: "Ability names",
            for (n, emblem, tip) in NAMINGS {
                button {
                    class: if naming == n { "seg active" } else { "seg" },
                    title: tip,
                    onclick: move |_| *ABILITY_NAMING.write() = n,
                    if let Some(src) = emblem {
                        img { class: "naming-emblem", src: *src, alt: tip }
                    } else {
                        "Log"
                    }
                }
            }
        }
    }
}

/// Whether the effect and usage tables show defensive cooldowns only; one
/// setting shared by every table that has the button, kept for the session
pub static DEFENSIVE_ONLY: GlobalSignal<bool> = Signal::global(|| false);

/// The "defensive cooldowns only" toggle. `compact` drops the label.
#[component]
pub fn DefensivePill(#[props(default)] compact: bool, #[props(default)] class: &'static str) -> Element {
    rsx! {
        div { class: "filter-pills {class}",
            button {
                class: if DEFENSIVE_ONLY() { "seg active" } else { "seg" },
                title: "Only defensive cooldowns and their effects",
                onclick: move |_| *DEFENSIVE_ONLY.write() = !DEFENSIVE_ONLY(),
                i { class: "fa-solid fa-shield-halved" }
                if !compact {
                    " Defensive"
                }
            }
        }
    }
}
