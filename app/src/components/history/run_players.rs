//! A run's players over the whole run: deaths split by boss pulls and trash,
//! and each metric's total and share of the raid, over boss pulls, trash or
//! both. No averages: the fights differ too much for a mean to say anything.
//! Then who died on which boss.

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::{RunBoss, RunPlayer, Totals};

use crate::components::PlayerName;
use crate::components::class_icons::{get_class_icon, get_role_icon};

#[derive(Clone, Copy, PartialEq)]
enum Metric {
    Damage,
    Healing,
    Taken,
    Received,
}

/// Metric, header, color class, header tooltip
const METRICS: [(Metric, &str, &str, &str); 4] = [
    (
        Metric::Damage,
        "Damage Dealt",
        "run-m-damage",
        "Total damage dealt to every target",
    ),
    (
        Metric::Healing,
        "Effective Healing",
        "run-m-healing",
        "Total effective healing done (overhealing excluded)",
    ),
    (Metric::Taken, "Damage Taken", "run-m-taken", "Total damage taken"),
    (
        Metric::Received,
        "Healing Received",
        "run-m-received",
        "Total effective healing received",
    ),
];

/// The shown value and, for healing, the raw one
fn pick(t: &Totals, m: Metric) -> (i64, Option<i64>) {
    match m {
        Metric::Damage => (t.damage, None),
        Metric::Healing => (t.healing, Some(t.healing_raw)),
        Metric::Taken => (t.taken, None),
        Metric::Received => (t.received, Some(t.received_raw)),
    }
}

/// Which fights the totals count
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Both,
    Boss,
    Trash,
}

const SCOPES: [(Scope, &str, &str); 3] = [
    (Scope::Both, "Both", "Boss pulls and trash together, the split beneath"),
    (Scope::Boss, "Boss", "Boss Pulls Only"),
    (Scope::Trash, "Trash", "Trash Fights Only"),
];

fn scoped(p: &RunPlayer, scope: Scope) -> Totals {
    match scope {
        Scope::Both => p.boss + p.trash,
        Scope::Boss => p.boss,
        Scope::Trash => p.trash,
    }
}

#[component]
fn PlayerCell(p: RunPlayer) -> Element {
    rsx! {
        span { class: "pull-discipline",
            // Every discipline played in the run, first played first
            for spec in p.specs.iter() {
                span { class: "run-player-spec", title: "{spec.discipline}",
                    if let Some(icon) = get_role_icon(&spec.role_icon) {
                        img { class: "role-icon", src: *icon, alt: "" }
                    }
                    if let Some(icon) = get_class_icon(&spec.discipline_icon) {
                        img { class: "discipline-icon", src: *icon, alt: "" }
                    }
                }
            }
            PlayerName { name: p.name.clone(), rating: p.item_rating }
        }
    }
}

/// A column the players table sorts by
#[derive(Clone, Copy, PartialEq)]
enum Col {
    Name,
    Deaths,
    DeathsBoss,
    DeathsTrash,
    First,
    Metric(Metric),
    Active,
}

/// `has_trash`: the run's history carries trash fights (version 9 and later);
/// without them the totals are boss pulls only. `combat_secs` is the raid's
/// boss plus trash fight time, for the Active share.
#[component]
pub(super) fn RunPlayers(
    players: Vec<RunPlayer>,
    me: String,
    has_trash: bool,
    combat_secs: i64,
    european: bool,
) -> Element {
    // Any header sorts by its column; a second click reverses it
    let mut sort = use_signal(|| (Col::Metric(Metric::Damage), true));
    let (by, desc) = *sort.read();
    // Bumped on every sort or filter change: rows are rebuilt rather than moved,
    // because a moved row kept its old bar background
    let mut layout = use_signal(|| 0u32);
    let generation = *layout.read();
    let mut on_sort = move |c: Col| {
        sort.set(if by == c { (c, !desc) } else { (c, c != Col::Name) });
        layout += 1;
    };
    let sort_class = move |c: Col| match (by == c, desc) {
        (false, _) => "sortable-header",
        (true, true) => "sortable-header sorted desc",
        (true, false) => "sortable-header sorted asc",
    };
    let mut scope_sig = use_signal(|| Scope::Both);
    let scope = if has_trash { *scope_sig.read() } else { Scope::Boss };
    let value = move |p: &RunPlayer, m: Metric| pick(&scoped(p, scope), m).0;
    let raid: Vec<i64> = METRICS
        .iter()
        .map(|(m, ..)| players.iter().map(|p| value(p, *m)).sum())
        .collect();
    // Bars measure against the top player, so differences show
    let top: Vec<i64> = METRICS
        .iter()
        .map(|(m, ..)| players.iter().map(|p| value(p, *m)).max().unwrap_or(0))
        .collect();
    let active_of = move |p: &RunPlayer| {
        if combat_secs > 0 {
            (p.combat_secs * 1000 / combat_secs).min(1000)
        } else {
            0
        }
    };
    let mut rows: Vec<&RunPlayer> = players.iter().collect();
    rows.sort_by(|a, b| {
        let key = |p: &RunPlayer| match by {
            Col::Name => 0,
            Col::Deaths => i64::from(p.deaths_boss + p.deaths_trash),
            Col::DeathsBoss => i64::from(p.deaths_boss),
            Col::DeathsTrash => i64::from(p.deaths_trash),
            Col::First => i64::from(p.first_deaths),
            Col::Metric(m) => value(p, m),
            Col::Active => active_of(p),
        };
        let ord = key(a).cmp(&key(b));
        let ord = if desc { ord.reverse() } else { ord };
        // Names: the picked direction; otherwise ties read A to Z
        match by {
            Col::Name if desc => b.name.cmp(&a.name),
            Col::Name => a.name.cmp(&b.name),
            _ => ord.then_with(|| a.name.cmp(&b.name)),
        }
    });

    let fmt = move |n: i64| {
        if n > 0 {
            formatting::format_compact(n, european)
        } else {
            String::new()
        }
    };
    let count = |n: u32| if n > 0 { n.to_string() } else { String::new() };

    rsx! {
        div { class: "run-section",
            div { class: "run-section-head",
                h4 { "Players" }
                if has_trash {
                    div { class: "filter-pills", title: "Which fights the totals count",
                        for (k, label, tip) in SCOPES {
                            button {
                                class: if k == scope { "seg active" } else { "seg" },
                                title: "{tip}",
                                onclick: move |_| {
                                    scope_sig.set(k);
                                    layout += 1;
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
            div { class: "pull-history-table-wrap",
                table { class: "pull-history-table run-players-table",
                    thead {
                        tr {
                            th { rowspan: "2", class: sort_class(Col::Name), onclick: move |_| on_sort(Col::Name), "Player" }
                            for (m, label, color, tip) in METRICS.iter() {
                                th {
                                    key: "{label}",
                                    rowspan: "2",
                                    class: format!("run-num run-metric run-group-start {color} {}", sort_class(Col::Metric(*m))),
                                    title: "{tip}",
                                    onclick: {
                                        let m = *m;
                                        move |_| on_sort(Col::Metric(m))
                                    },
                                    "{label}"
                                }
                            }
                            th {
                                rowspan: "2",
                                class: format!("run-num run-group-start run-narrow {}", sort_class(Col::Active)),
                                title: "Share of the raid's boss and trash fight time they were in",
                                onclick: move |_| on_sort(Col::Active),
                                "Active"
                            }
                            th { colspan: if has_trash { "4" } else { "2" }, class: "run-group run-deaths-head", "Deaths" }
                        }
                        tr {
                            th { class: format!("run-num run-group-start run-narrow {}", sort_class(Col::Deaths)), onclick: move |_| on_sort(Col::Deaths), "Total" }
                            if has_trash {
                                th { class: format!("run-num run-narrow {}", sort_class(Col::DeathsBoss)), onclick: move |_| on_sort(Col::DeathsBoss), "Boss" }
                                th { class: format!("run-num run-narrow {}", sort_class(Col::DeathsTrash)), onclick: move |_| on_sort(Col::DeathsTrash), "Trash" }
                            }
                            th {
                                class: format!("run-num run-narrow {}", sort_class(Col::First)),
                                title: "Died first in a boss pull",
                                onclick: move |_| on_sort(Col::First),
                                "First"
                            }
                        }
                    }
                    tbody {
                        for p in rows {
                            tr { key: "{p.name}:{generation}",
                                class: if p.name == me { "run-player-me" } else { "" },
                                td { PlayerCell { p: p.clone() } }
                                for (i, (m, label, color, _)) in METRICS.iter().enumerate() {
                                    {
                                        let (v, raw) = pick(&scoped(p, scope), *m);
                                        let share = if raid[i] > 0 { v as f64 * 100.0 / raid[i] as f64 } else { 0.0 };
                                        let fill = if top[i] > 0 { v as f64 * 100.0 / top[i] as f64 } else { 0.0 };
                                        let raw_note = raw.filter(|r| *r != v && *r > 0).map(|r| format!(" · raw {}", fmt(r))).unwrap_or_default();
                                        let title = format!("{} % of the raid{raw_note}", formatting::format_decimal(share as f32, 1, european));
                                        rsx! {
                                            td {
                                                key: "{label}",
                                                class: "run-num run-metric run-group-start {color}",
                                                title: if v > 0 { "{title}" } else { "" },
                                                // The stop is written out (not a custom property) so WebKit repaints it
                                                style: "background-image: linear-gradient(to right, var(--metric-bar) {fill:.1}%, transparent {fill:.1}%)",
                                                if v > 0 {
                                                    span { class: "run-metric-total", {fmt(v)} }
                                                    // Share of the raid's total; the bar is against the top player, as on the overlays
                                                    span { class: "run-metric-share",
                                                        {format!("{} %", formatting::format_decimal(share as f32, 1, european))}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                td { class: "run-num run-group-start run-narrow run-active",
                                    // Share of the run spent in fights, as a bar like the metrics beside it
                                    style: "background-image: linear-gradient(to right, var(--active-bar) {active_of(p) / 10}%, transparent {active_of(p) / 10}%)",
                                    if active_of(p) >= 5 { {format!("{} %", (active_of(p) + 5) / 10)} } else if active_of(p) > 0 { "<1 %" }
                                }
                                td { class: "run-num run-group-start run-narrow run-deaths", {count(p.deaths_boss + p.deaths_trash)} }
                                if has_trash {
                                    td { class: "run-num run-narrow run-deaths-part", {count(p.deaths_boss)} }
                                    td { class: "run-num run-narrow run-deaths-part", {count(p.deaths_trash)} }
                                }
                                td { class: "run-num run-narrow run-deaths-part", {count(p.first_deaths)} }
                            }
                        }
                    }
                    // The raid as a whole, under the same filter
                    tfoot {
                        tr { class: "run-raid-total",
                            td { "Raid Total" }
                            for (i, (_, label, color, _)) in METRICS.iter().enumerate() {
                                td { key: "{label}", class: "run-num run-metric run-group-start {color}",
                                    span { class: "run-metric-total", {fmt(raid[i])} }
                                }
                            }
                            td { class: "run-num run-group-start run-narrow" }
                            td { class: "run-num run-group-start run-narrow run-deaths",
                                {count(players.iter().map(|p| p.deaths_boss + p.deaths_trash).sum())}
                            }
                            if has_trash {
                                td { class: "run-num run-narrow", {count(players.iter().map(|p| p.deaths_boss).sum())} }
                                td { class: "run-num run-narrow", {count(players.iter().map(|p| p.deaths_trash).sum())} }
                            }
                            td { class: "run-num run-narrow" }
                        }
                    }
                }
            }
        }
    }
}

/// Who died on each boss, most deaths first, with trash last; only bosses
/// with a death
#[component]
pub(super) fn DeathsByBoss(players: Vec<RunPlayer>, bosses: Vec<RunBoss>, has_trash: bool) -> Element {
    let who = |count: &dyn Fn(&RunPlayer) -> u32| {
        let mut v: Vec<(String, u32, Option<u16>)> = players
            .iter()
            .map(|p| (p.name.clone(), count(p), p.item_rating))
            .filter(|(_, n, _)| *n > 0)
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    };
    let mut rows: Vec<(String, Vec<(String, u32, Option<u16>)>)> = bosses
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.clone(), who(&|p| p.deaths_by_boss.get(i).copied().unwrap_or(0))))
        .collect();
    if has_trash {
        rows.push(("Trash".to_string(), who(&|p| p.deaths_trash)));
    }
    rows.retain(|(_, v)| !v.is_empty());
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "run-section",
            h4 { "Deaths by Boss" }
            div { class: "pull-history-table-wrap",
                table { class: "pull-history-table run-deaths-table",
                    tbody {
                        for (boss, list) in rows {
                            tr { key: "{boss}",
                                td { class: if boss == "Trash" { "run-deaths-boss trash" } else { "run-deaths-boss" }, "{boss}" }
                                td { class: "run-num run-narrow run-deaths", "{list.iter().map(|(_, n, _)| n).sum::<u32>()}" }
                                td { class: "run-deaths-who",
                                    for (name, n, rating) in list.iter() {
                                        span { key: "{name}", class: "run-death-chip",
                                            PlayerName { name: name.clone(), rating: *rating }
                                            if *n > 1 {
                                                span { class: "run-death-times", "×{n}" }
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
