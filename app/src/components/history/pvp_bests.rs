//! Personal bests: the highest single match for each scoreboard number that
//! is better when higher (not damage taken or deaths), within the page's
//! filters. A card opens its match.

use dioxus::prelude::*;

use baras_types::history::PvpMatchRow;

use super::pvp_trends::{METRICS, shown};
use crate::components::use_file_opener;

#[component]
pub(super) fn PvpBests(
    rows: ReadSignal<Vec<PvpMatchRow>>,
    european: bool,
    /// Cards that open the row (the warzone match count)
    #[props(default)]
    children: Element,
) -> Element {
    let opener = use_file_opener();
    let rows = rows.read();
    let has_stats = rows.iter().any(|r| r.stats.is_some());
    rsx! {
        div { class: "history-cards pvp-bests",
            {children}
            for m in METRICS.iter().filter(|m| has_stats && m.best) {
                {
                    // The earliest match wins a tie: the record stood from then
                    let best = rows
                        .iter()
                        .filter_map(|r| r.stats.map(|s| ((m.pick)(&s), r)))
                        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.timestamp.cmp(&a.1.timestamp)));
                    match best {
                        Some((v, r)) if v > 0 => {
                            let path = r.path.clone();
                            let eid = r.encounter_id;
                            rsx! {
                                div {
                                    key: "{m.title}",
                                    class: if path.is_some() { "history-card pvp-best" } else { "history-card" },
                                    title: if path.is_some() { "Your highest in one match; click to open it" } else { "Your highest in one match" },
                                    onclick: move |_| {
                                        if let Some(path) = path.clone() && !opener.busy() {
                                            opener.open(path, Some(eid));
                                        }
                                    },
                                    div { class: "k", "Best {m.title}" }
                                    div { class: "v", style: "color: var({m.color})", {shown(v, m.compact, european)} }
                                    div { class: "sub", "{r.map}" }
                                    div { class: "sub", {crate::display::date_short(&r.timestamp)} }
                                }
                            }
                        }
                        _ => rsx! {},
                    }
                }
            }
        }
    }
}
