//! Challenges tab: each boss challenge both pulls share, as stored (never cut
//! to the window), for the whole pull or one occurrence

use std::collections::HashMap;

use dioxus::prelude::*;

use baras_types::{ChallengeShows, ChallengeValue, CompareChallenge, RaidOverviewRow, pair_players};

use super::numbers::{Head, cell, change_cell, player_cell};
use super::{Card, Shown};

#[component]
pub(super) fn ChallengesView(
    a: Shown,
    b: Shown,
    labels: (String, String),
    focus: Option<(String, String)>,
    european: bool,
) -> Element {
    // Side A's order; only challenges both pulls have
    let shared: Vec<(CompareChallenge, CompareChallenge)> = a
        .data
        .challenges
        .iter()
        .filter_map(|ca| {
            let cb = b.data.challenges.iter().find(|cb| cb.name == ca.name)?;
            Some((ca.clone(), cb.clone()))
        })
        .collect();
    rsx! {
        for (ca, cb) in shared {
            ChallengeCard {
                key: "{ca.name}",
                a: ca,
                b: cb,
                players_a: a.data.players.clone(),
                players_b: b.data.players.clone(),
                ratings: (a.data.item_ratings.clone(), b.data.item_ratings.clone()),
                labels: labels.clone(),
                focus: focus.clone(),
                european,
            }
        }
    }
}

/// Every player with a value, as overview rows for pairing. A player outside
/// the window's overview (a phase this side never reached) takes the other
/// side's row of that name, so the two still pair by name, else a plain row.
fn rows_of(values: &[ChallengeValue], players: &[RaidOverviewRow], other: &[RaidOverviewRow]) -> Vec<RaidOverviewRow> {
    let named = |rows: &[RaidOverviewRow], name: &str| rows.iter().find(|r| r.name == name).cloned();
    values
        .iter()
        .map(|v| {
            named(players, &v.name)
                .or_else(|| named(other, &v.name))
                .unwrap_or(RaidOverviewRow {
                    name: v.name.clone(),
                    entity_type: "Player".into(),
                    ..Default::default()
                })
        })
        .collect()
}

/// The picked occurrence, or the whole pull when the pulls no longer have it
fn occurrence(picked: usize, count: usize) -> usize {
    if picked > count { 0 } else { picked }
}

#[component]
fn ChallengeCard(
    a: CompareChallenge,
    b: CompareChallenge,
    players_a: Vec<RaidOverviewRow>,
    players_b: Vec<RaidOverviewRow>,
    /// Item ratings of the A and B pulls
    ratings: (HashMap<String, u16>, HashMap<String, u16>),
    labels: (String, String),
    focus: Option<(String, String)>,
    european: bool,
) -> Element {
    // 0 is the whole pull, N the N-th occurrence
    let mut occ = use_signal(|| 0usize);
    // With both, the total leads as on the challenge overlay
    let mut rate = use_signal(|| a.shows == ChallengeShows::PerSecond);
    let both = a.shows == ChallengeShows::TotalAndPerSecond;
    // Higher is better, unless neither way is
    let better = (!a.neutral).then_some(false);
    let count = a.occurrences.len().max(b.occurrences.len());
    let sel = occurrence(occ(), count);
    let pick = |c: &CompareChallenge| match sel {
        0 => Some(c.total.clone()),
        n => c.occurrences.get(n - 1).cloned(),
    };
    // A side without this occurrence shows dashes
    let (va, vb) = (pick(&a), pick(&b));
    let (ra, rb) = (
        rows_of(va.as_deref().unwrap_or_default(), &players_a, &players_b),
        rows_of(vb.as_deref().unwrap_or_default(), &players_b, &players_a),
    );
    let value = |vals: &Option<Vec<ChallengeValue>>, r: Option<&RaidOverviewRow>| {
        let r = r?;
        let v = vals.as_ref()?.iter().find(|v| v.name == r.name)?;
        if rate() { v.per_second } else { Some(v.value) }
    };
    let mut rows: Vec<(Option<&RaidOverviewRow>, Option<&RaidOverviewRow>)> =
        pair_players(&ra, &rb, |r| value(&va, Some(r)).or(value(&vb, Some(r))).unwrap_or(0.0))
            .into_iter()
            .map(|(i, j, _)| (i.map(|i| &ra[i]), j.map(|j| &rb[j])))
            .collect();
    let top =
        |r: &(Option<&RaidOverviewRow>, Option<&RaidOverviewRow>)| value(&va, r.0).or(value(&vb, r.1)).unwrap_or(0.0);
    rows.sort_by(|x, y| top(y).total_cmp(&top(x)));
    // A second name column only when some row is not the same player twice
    let mixed = rows.iter().any(|(x, y)| x.map(|r| &r.name) != y.map(|r| &r.name));
    let total = |vals: &Option<Vec<ChallengeValue>>| {
        vals.as_ref().map(|v| {
            v.iter()
                .map(|x| if rate() { x.per_second.unwrap_or(0.0) } else { x.value })
                .sum::<f64>()
        })
    };
    let (total_a, total_b) = (total(&va), total(&vb));
    let focused = |x: Option<&RaidOverviewRow>, y: Option<&RaidOverviewRow>| {
        focus
            .as_ref()
            .is_some_and(|(fa, fb)| x.is_some_and(|r| &r.name == fa) || y.is_some_and(|r| &r.name == fb))
    };
    let rated = |m: &HashMap<String, u16>, r: Option<&RaidOverviewRow>| m.get(&r?.name).copied();
    let title = if rate() {
        format!("{} per Second", a.name)
    } else {
        a.name.clone()
    };
    rsx! {
        Card { title,
            if both || count > 0 {
                div { class: "flex items-center gap-md compare-occ",
                    if both {
                        div { class: "filter-pills",
                            for (label, per_second) in [("Total", false), ("Per Second", true)] {
                                button {
                                    key: "{label}",
                                    class: if rate() == per_second { "seg active" } else { "seg" },
                                    onclick: move |_| rate.set(per_second),
                                    "{label}"
                                }
                            }
                        }
                    }
                    if count > 0 {
                        div { class: "filter-pills", title: "Whole pull or one occurrence",
                            for n in 0..=count {
                                button {
                                    key: "{n}",
                                    class: if sel == n { "seg active" } else { "seg" },
                                    onclick: move |_| occ.set(n),
                                    if n == 0 { "All" } else { "{n}" }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "pull-history-table-wrap",
                table { class: "pull-history-table compare-table",
                    Head { first: "Player", labels, last: mixed.then_some("Player") }
                    tbody {
                        for (i, (x, y)) in rows.iter().enumerate() {
                            tr { key: "{i}", class: if focused(*x, *y) { "compare-focus-row" },
                                td {
                                    {if mixed {
                                        player_cell(*x, (rated(&ratings.0, *x), None))
                                    } else {
                                        player_cell(x.or(*y), (rated(&ratings.0, *x), rated(&ratings.1, *y)))
                                    }}
                                }
                                td { class: "num", {cell(value(&va, *x), european)} }
                                {change_cell(value(&va, *x), value(&vb, *y), better, european)}
                                td { class: "num", {cell(value(&vb, *y), european)} }
                                if mixed {
                                    td { {player_cell(*y, (rated(&ratings.1, *y), None))} }
                                }
                            }
                        }
                    }
                    tfoot {
                        tr { class: "compare-total",
                            td { "Raid" }
                            td { class: "num", {cell(total_a, european)} }
                            {change_cell(total_a, total_b, better, european)}
                            td { class: "num", {cell(total_b, european)} }
                            if mixed {
                                td {}
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::PairedBy;

    #[test]
    fn an_occurrence_the_pulls_lack_falls_back_to_the_total() {
        assert_eq!(occurrence(3, 2), 0);
        assert_eq!(occurrence(2, 2), 2);
    }

    #[test]
    fn a_player_outside_the_window_still_pairs_by_name() {
        let vexa = RaidOverviewRow {
            name: "Vexa".into(),
            entity_type: "Player".into(),
            role_icon: Some("dps".into()),
            discipline_name: Some("Lightning".into()),
            ..Default::default()
        };
        let values = [ChallengeValue {
            name: "Vexa".into(),
            value: 5.0,
            per_second: None,
        }];
        let a = rows_of(&values, std::slice::from_ref(&vexa), &[]);
        // B never reached the cut's phase: no overview rows on that side
        let b = rows_of(&values, &[], std::slice::from_ref(&vexa));
        let pairs = pair_players(&a, &b, |_| 0.0);
        assert_eq!(pairs, vec![(Some(0), Some(0), PairedBy::Name)]);
    }
}
