//! The PvP boards: maps, your disciplines, and the people you play with and
//! against, each a tally of matches (arenas: with the record). A board row
//! can toggle its name as a filter.

use dioxus::prelude::*;

use baras_types::history::{PvpMatchRow, discipline_mirror};

use crate::components::PlayerName;
use crate::components::class_icons::get_class_icon;

/// One board line: how often, and (arenas) the record
#[derive(Clone, PartialEq)]
pub(super) struct Tally {
    name: String,
    /// Discipline icon file, on the disciplines board
    icon: Option<String>,
    /// Hover text when it says more than the name
    tip: Option<String>,
    /// Item rating at the person's latest match that logged one (people boards)
    rating: Option<u16>,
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
                        tip: None,
                        rating: None,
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

/// Each person's item rating at their latest match that logged one
pub(super) fn rate_people(board: &mut [Tally], rows: &[PvpMatchRow]) {
    for t in board {
        t.rating = rows
            .iter()
            .filter_map(|r| Some((&r.timestamp, r.players.iter().find(|p| p.name == t.name)?.item_rating?)))
            .max_by(|a, b| a.0.cmp(b.0))
            .map(|(_, rating)| rating);
    }
}

/// Board keys for a list of names (no icons)
pub(super) fn keyed(names: Vec<&str>) -> Vec<(&str, Option<&str>)> {
    names.into_iter().map(|n| (n, None)).collect()
}

/// Enemy disciplines faced: a match counts once per discipline however many
/// opponents played it, mirrors as one line under the Imperial name.
/// Opponents whose discipline was never detected are left out.
pub(super) fn versus_disciplines(rows: &[PvpMatchRow]) -> Vec<Tally> {
    let mut out = tally(rows, |r| {
        let mut keys: Vec<(&str, Option<&str>)> = Vec::new();
        for d in r
            .players
            .iter()
            .filter(|p| !p.friendly)
            .filter_map(|p| p.discipline.as_deref())
        {
            let key = discipline_mirror(d).map_or(d, |(imperial, _)| imperial);
            if !keys.iter().any(|(k, _)| *k == key) {
                keys.push((key, None));
            }
        }
        keys
    });
    for t in &mut out {
        t.icon = Some(format!("{}.png", t.name.to_lowercase().replace(' ', "-")));
        if let Some((imperial, republic)) = discipline_mirror(&t.name) {
            t.tip = Some(format!("{imperial} / {republic}"));
        }
    }
    out
}

/// Opponents the player traded killing blows with: matches faced, then kills
/// (`wins`) and deaths (`losses`) against each, most blows first
pub(super) fn killing_blows(rows: &[PvpMatchRow]) -> Vec<Tally> {
    let mut out = tally(rows, |r| keyed(names(r, false)));
    for t in &mut out {
        let duels = rows
            .iter()
            .flat_map(|r| &r.players)
            .filter(|p| !p.friendly && p.name == t.name);
        (t.wins, t.losses) = duels.fold((0, 0), |(k, d), p| (k + p.kills, d + p.deaths));
    }
    out.retain(|t| t.wins + t.losses > 0);
    rate_people(&mut out, rows);
    out.sort_by(|a, b| {
        (b.wins + b.losses)
            .cmp(&(a.wins + a.losses))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Rows a board shows before "Show All"
const BOARD_ROWS: usize = 7;

/// Name, matches, and (arenas) W–L with the rate. With `on_pick`, a row
/// toggles that name as a filter. Long boards start at `BOARD_ROWS`.
#[component]
pub(super) fn Board(
    title: &'static str,
    icon: &'static str,
    rows: Vec<Tally>,
    record: bool,
    /// The record is kills and deaths: its last column is the K/D ratio, not a win rate
    #[props(default)]
    kd: bool,
    /// Names shown as picked
    #[props(default)]
    active: Vec<String>,
    #[props(default)] on_pick: Option<EventHandler<String>>,
) -> Element {
    let mut expanded = use_signal(|| false);
    let total = rows.len();
    let shown = if expanded() { total } else { BOARD_ROWS.min(total) };
    rsx! {
        div { class: "pvp-board",
            h4 { i { class: "{icon}" } "{title}" }
            if rows.is_empty() {
                div { class: "empty", "Nothing here yet" }
            } else {
                table {
                    tbody {
                        for t in rows.iter().take(shown) {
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
                                        td { class: "name", title: t.tip.as_deref().unwrap_or(&t.name),
                                            if let Some(icon) = t.icon.as_deref().and_then(get_class_icon) {
                                                img { class: "discipline-icon", src: *icon, alt: "" }
                                            }
                                            PlayerName { name: t.name.clone(), rating: t.rating }
                                        }
                                        td { class: "num", "{t.matches}" }
                                        if record {
                                            td { class: "num", "{t.wins}–{t.losses}" }
                                        }
                                        if record && kd {
                                            td { class: "num", title: "Kills per death", {format!("{:.2}", t.wins as f32 / t.losses.max(1) as f32)} }
                                        } else if record {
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
                if total > BOARD_ROWS {
                    div { class: "pvp-board-more",
                        button { class: "btn btn-xs btn-ghost", onclick: move |_| expanded.toggle(),
                            if expanded() { "Show Less" } else { "Show All ({total})" }
                        }
                    }
                }
            }
        }
    }
}
