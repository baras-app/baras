//! The PvP boards: maps, your disciplines, and the people you play with and
//! against, each a tally of matches (arenas: with the record). A board row
//! can toggle its name as a filter.

use dioxus::prelude::*;

use baras_types::history::PvpMatchRow;

use crate::components::class_icons::get_class_icon;

/// One board line: how often, and (arenas) the record
#[derive(Clone, PartialEq)]
pub(super) struct Tally {
    name: String,
    /// Discipline icon file, on the disciplines board
    icon: Option<String>,
    matches: u32,
    wins: u32,
    losses: u32,
}

/// Count matches per key; a match contributes to every key `keys` yields
/// (a map once, every teammate on the field).
pub(super) fn tally<'a>(
    rows: &'a [PvpMatchRow],
    keys: impl Fn(&'a PvpMatchRow) -> Vec<(&'a str, Option<&'a str>)>,
) -> Vec<Tally> {
    let mut out: Vec<Tally> = Vec::new();
    for r in rows {
        for (k, icon) in keys(r) {
            let i = match out.iter().position(|t| t.name == k) {
                Some(i) => i,
                None => {
                    out.push(Tally {
                        name: k.to_string(),
                        icon: icon.map(str::to_string),
                        matches: 0,
                        wins: 0,
                        losses: 0,
                    });
                    out.len() - 1
                }
            };
            let t = &mut out[i];
            t.matches += 1;
            t.wins += u32::from(r.won == Some(true));
            t.losses += u32::from(r.won == Some(false));
        }
    }
    out.sort_by(|a, b| b.matches.cmp(&a.matches).then_with(|| a.name.cmp(&b.name)));
    out
}

pub(super) fn win_rate(wins: u32, losses: u32) -> Option<u32> {
    (wins + losses > 0).then(|| wins * 100 / (wins + losses))
}

/// Teammates (`friendly`) or opponents of a match
pub(super) fn names(r: &PvpMatchRow, friendly: bool) -> Vec<&str> {
    r.players
        .iter()
        .filter(|p| p.friendly == friendly)
        .map(|p| p.name.as_str())
        .collect()
}

/// Board keys for a list of names (no icons)
pub(super) fn keyed(names: Vec<&str>) -> Vec<(&str, Option<&str>)> {
    names.into_iter().map(|n| (n, None)).collect()
}

/// Name, matches, and (arenas) W–L with the rate. With `on_pick`, a row
/// toggles that name as a filter.
#[component]
pub(super) fn Board(
    title: &'static str,
    icon: &'static str,
    rows: Vec<Tally>,
    record: bool,
    /// Names shown as picked
    #[props(default)]
    active: Vec<String>,
    #[props(default)] on_pick: Option<EventHandler<String>>,
) -> Element {
    rsx! {
        div { class: "pvp-board",
            h4 { i { class: "{icon}" } "{title}" }
            if rows.is_empty() {
                div { class: "empty", "Nothing here yet" }
            } else {
                table {
                    tbody {
                        for t in rows.iter() {
                            {
                                let name = t.name.clone();
                                let pickable = on_pick.is_some();
                                let is_active = pickable && active.contains(&t.name);
                                let rate = win_rate(t.wins, t.losses);
                                rsx! {
                                    tr {
                                        key: "{t.name}",
                                        class: format!("{}{}", if pickable { "pick" } else { "" }, if is_active { " active" } else { "" }),
                                        onclick: move |_| if let Some(h) = &on_pick { h.call(name.clone()) },
                                        td { class: "name", title: "{t.name}",
                                            if let Some(icon) = t.icon.as_deref().and_then(get_class_icon) {
                                                img { class: "discipline-icon", src: *icon, alt: "" }
                                            }
                                            "{t.name}"
                                        }
                                        td { class: "num", "{t.matches}" }
                                        if record {
                                            td { class: "num", "{t.wins}–{t.losses}" }
                                            td { class: "num",
                                                if let Some(p) = rate {
                                                    span { class: if p >= 50 { "pvp-rate up" } else { "pvp-rate down" }, "{p} %" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
