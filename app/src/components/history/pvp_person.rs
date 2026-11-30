//! Finding someone you played with or against: a name search that sets the
//! page's player filter, and a head-to-head line for the picked player.

use dioxus::prelude::*;

use baras_types::history::PvpMatchRow;

use super::overview::short_ts;

/// Name box with suggestions from every player seen in the current mode. A
/// name from the list picks that player; the box then clears, and the
/// toolbar chip shows who is picked.
#[component]
pub(super) fn PersonSearch(names: Vec<String>, on_pick: EventHandler<String>) -> Element {
    let mut text = use_signal(String::new);
    let mut commit = move |names: &[String]| {
        let typed = text.peek().trim().to_string();
        // Exact name first, else the one name the text uniquely starts
        let lower = typed.to_lowercase();
        let hit = names.iter().find(|n| **n == typed).or_else(|| {
            let mut starts = names.iter().filter(|n| n.to_lowercase().starts_with(&lower));
            match (starts.next(), starts.next()) {
                (Some(one), None) if !lower.is_empty() => Some(one),
                _ => None,
            }
        });
        if let Some(name) = hit {
            on_pick.call(name.clone());
            text.set(String::new());
        }
    };
    rsx! {
        span { class: "pvp-person-search",
            i { class: "fa-solid fa-magnifying-glass" }
            input {
                r#type: "text",
                list: "pvp-person-names",
                placeholder: "Find a player…",
                title: "Show only matches with this player, on either side",
                value: "{text}",
                oninput: move |e| text.set(e.value()),
                onchange: {
                    let names = names.clone();
                    move |_| commit(&names)
                },
                onkeydown: {
                    let names = names.clone();
                    move |e: KeyboardEvent| {
                        if e.key() == Key::Enter {
                            commit(&names);
                        }
                    }
                },
            }
            datalist { id: "pvp-person-names",
                for n in names.iter() {
                    option { key: "{n}", value: "{n}" }
                }
            }
        }
    }
}

/// With and against counts (arenas: the record in each), when you last met,
/// and the disciplines they played. `rows` are the matches already narrowed
/// to this player.
#[component]
pub(super) fn HeadToHead(person: String, rows: Vec<PvpMatchRow>, arena: bool) -> Element {
    let side = |friendly: bool| {
        let mut n = 0;
        let (mut w, mut l) = (0, 0);
        for r in rows
            .iter()
            .filter(|r| r.players.iter().any(|p| p.name == person && p.friendly == friendly))
        {
            n += 1;
            w += u32::from(r.won == Some(true));
            l += u32::from(r.won == Some(false));
        }
        (n, w, l)
    };
    let (with, with_w, with_l) = side(true);
    let (against, vs_w, vs_l) = side(false);
    let last = rows.iter().map(|r| r.timestamp.as_str()).max().map(short_ts);
    let mut disciplines: Vec<&str> = rows
        .iter()
        .flat_map(|r| r.players.iter())
        .filter(|p| p.name == person)
        .filter_map(|p| p.discipline.as_deref())
        .collect();
    disciplines.sort_unstable();
    disciplines.dedup();
    let record = |n: u32, w: u32, l: u32| {
        if arena && w + l > 0 {
            format!("{n} · {w}–{l}")
        } else {
            n.to_string()
        }
    };

    rsx! {
        div { class: "pvp-h2h",
            span { class: "pvp-h2h-name", i { class: "fa-solid fa-user" } " {person}" }
            span { class: "pvp-h2h-item", title: "Matches on your team", span { class: "k", "With" } " {record(with, with_w, with_l)}" }
            span { class: "pvp-h2h-item", title: "Matches on the other team", span { class: "k", "Against" } " {record(against, vs_w, vs_l)}" }
            if let Some(last) = last {
                span { class: "pvp-h2h-item", span { class: "k", "Last seen" } " {last}" }
            }
            if !disciplines.is_empty() {
                span { class: "pvp-h2h-item", title: "Disciplines seen on this player", span { class: "k", "Played" } " {disciplines.join(\", \")}" }
            }
        }
    }
}
