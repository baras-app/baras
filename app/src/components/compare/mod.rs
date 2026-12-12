//! Compare pop-up: two pulls of one boss, or one player of each, lined up
//! over a matching window. The first pull is the one that was opened; the
//! second is picked. One column: who is compared, the controls, then the data.

mod navigator;
mod numbers;
mod picker;
mod player;
mod replay;
mod timeline;

use dioxus::prelude::*;

use baras_types::{
    CompareCandidates, CompareCut, CompareData, ComparePull, CompareSide, CompareSideData, RaidOverviewRow,
    pair_players,
};

use crate::api;
use crate::components::history::short_ts;
use navigator::{CutControl, Strips};
use numbers::{LineChart, Metric, PlayerTable, TakenTable, change_opt, num};
use picker::{PlayerPicker, PullLine, PullPicker};
use player::PlayerView;
use replay::ReplayPair;
use timeline::Timeline;

/// Opens the pop-up on an encounter of the open log
#[derive(Clone, Copy)]
pub struct CompareCtl(Signal<Option<u32>>);

impl CompareCtl {
    pub fn open(mut self, encounter_idx: u32) {
        self.0.set(Some(encounter_idx));
    }
}

pub fn use_compare_provider() -> CompareCtl {
    use_context_provider(|| CompareCtl(Signal::new(None)))
}

/// One side as shown: the class that carries its color, and its numbers
#[derive(Clone, PartialEq)]
pub(super) struct Shown {
    pub letter: &'static str,
    pub data: CompareSideData,
}

#[component]
pub fn CompareHost(european: bool) -> Element {
    let mut open = use_context::<CompareCtl>().0;
    // The compared data belongs to the log that was open
    api::use_tauri_event("active-file-changed", move |_| open.set(None));
    match open() {
        Some(idx) => rsx! {
            CompareModal { key: "{idx}", encounter_idx: idx, european, on_close: move |_| open.set(None) }
        },
        None => rsx! {},
    }
}

/// Newest other pull of the opened pull's own log, else the newest anywhere
fn default_b(c: &CompareCandidates) -> Option<ComparePull> {
    c.others
        .iter()
        .find(|p| p.row.filename == c.a.row.filename)
        .or_else(|| c.others.first())
        .cloned()
}

/// What each side is called in column heads and legends: the players when
/// they differ, else the pulls ("Pull 2", or the day or time across logs)
fn labels(a: &ComparePull, b: &ComparePull, who: Option<&(String, String)>) -> (String, String) {
    if let Some((pa, pb)) = who
        && pa != pb
    {
        return (pa.clone(), pb.clone());
    }
    if a.row.filename == b.row.filename {
        return (format!("Pull {}", a.number), format!("Pull {}", b.number));
    }
    let day = |p: &ComparePull| p.row.timestamp.get(..10).unwrap_or(&p.row.timestamp).to_string();
    if day(a) != day(b) {
        return (day(a), day(b));
    }
    let time = |p: &ComparePull| {
        short_ts(&p.row.timestamp)
            .split_once(' ')
            .map_or_else(String::new, |(_, t)| t.to_string())
    };
    (time(a), time(b))
}

/// The player `name` is paired with on the other side, else that side's top player
fn partner(name: &str, mine: &[RaidOverviewRow], theirs: &[RaidOverviewRow]) -> Option<String> {
    pair_players(mine, theirs, |r| r.dps)
        .into_iter()
        .find_map(|(i, j, _)| (mine[i?].name == name).then_some(theirs[j?].name.clone()))
        .or_else(|| {
            theirs
                .iter()
                .filter(|r| r.entity_type == "Player")
                .max_by(|x, y| x.dps.total_cmp(&y.dps))
                .map(|r| r.name.clone())
        })
}

/// The headline number of a side: one player's, or the raid's players summed
fn total(d: &CompareSideData, player: Option<&str>, metric: Metric) -> Option<f64> {
    d.window?;
    let players = d.players.iter().filter(|r| r.entity_type == "Player");
    match player {
        Some(name) => players.clone().find(|r| r.name == name).map(|r| metric.of(r)),
        None => Some(players.map(|r| metric.of(r)).sum()),
    }
}

#[component]
fn CompareModal(encounter_idx: u32, european: bool, on_close: EventHandler<()>) -> Element {
    let candidates =
        use_resource(move || async move { api::compare_candidates(None, None, Some(encounter_idx)).await });
    let mut picked_b = use_signal(|| None::<ComparePull>);
    let mut cut = use_signal(CompareCut::default);
    let mut metric = use_signal(|| Metric::Damage);
    // The maps instead of the numbers; their data loads when first shown
    let mut on_replay = use_signal(|| false);
    // The player of each pull being compared; None is the whole raid
    let mut focus = use_signal(|| None::<(String, String)>);
    // A dummy parse is counted to its own kill unless a cut is chosen
    use_effect(move || {
        if let Some(Ok(c)) = &*candidates.read()
            && c.is_dummy
        {
            cut.set(CompareCut::WholePull);
        }
    });

    let data = use_resource(move || {
        let found = candidates.read().clone();
        let picked = picked_b();
        let cut = cut();
        async move {
            let c = found?.ok()?;
            let b = picked.or_else(|| default_b(&c))?;
            let (sa, sb) = (CompareSide::of(&c.a.row)?, CompareSide::of(&b.row)?);
            Some((c.a, b, api::compare_pulls(&sa, &sb, &cut).await))
        }
    });

    let is_dummy = matches!(&*candidates.read(), Some(Ok(c)) if c.is_dummy);
    let header = match &*candidates.read() {
        Some(Ok(c)) if c.is_dummy => c.a.row.discipline.clone().unwrap_or_default(),
        Some(Ok(c)) => format!(
            "{} · {}",
            c.a.row.boss,
            baras_types::history::short_difficulty(&c.a.row.difficulty)
        ),
        _ => String::new(),
    };

    let body = match (&*candidates.read(), &*data.read()) {
        (None, _) => rsx! { div { class: "empty-state-guidance text-muted", "Loading..." } },
        (Some(Err(e)), _) => rsx! { p { class: "hint hint-warning", "{e}" } },
        (Some(Ok(c)), _) if c.others.is_empty() && c.is_dummy => rsx! {
            div { class: "empty-state-guidance",
                strong { "No Other Parses of This Discipline" }
                span { class: "text-muted", "Compare needs a second parse of the same discipline on the same dummy." }
            }
        },
        (Some(Ok(c)), _) if c.others.is_empty() => rsx! {
            div { class: "empty-state-guidance",
                strong { "No Other Pulls of This Boss" }
                span { class: "text-muted", "Compare needs a second pull on the same size and difficulty." }
            }
        },
        (Some(Ok(_)), None | Some(None)) => rsx! { div { class: "empty-state-guidance text-muted", "Loading..." } },
        (Some(Ok(c)), Some(Some((a_pull, b_pull, loaded)))) => {
            let sides = CompareSide::of(&a_pull.row).zip(CompareSide::of(&b_pull.row));
            // A dummy parse has one player: always that character against the other parse's
            let who = focus().or_else(|| {
                c.is_dummy
                    .then(|| (a_pull.row.character.clone(), b_pull.row.character.clone()))
            });
            let names = labels(a_pull, b_pull, who.as_ref());
            let ok = loaded.as_ref().ok();
            let m = metric();
            let (total_a, total_b) = (
                ok.and_then(|d| total(&d.a, who.as_ref().map(|w| w.0.as_str()), m)),
                ok.and_then(|d| total(&d.b, who.as_ref().map(|w| w.1.as_str()), m)),
            );
            let (change_text, change_class) = change_opt(total_a, total_b, m.lower_is_better(), european);
            let shown = |v: Option<f64>| v.map(|v| format!("{} {}", num(v, european), m.unit()));
            rsx! {
                // Who is compared: one line per side
                div { class: "compare-who",
                    div { class: "compare-who-line compare-A",
                        span { class: "compare-swatch" }
                        if let Some(d) = ok.filter(|_| !c.is_dummy) {
                            PlayerPicker {
                                current: who.as_ref().map(|w| w.0.clone()),
                                players: d.a.players.clone(),
                                on_pick: {
                                    let (mine, theirs, who) = (d.a.players.clone(), d.b.players.clone(), who.clone());
                                    move |name: Option<String>| {
                                        focus.set(name.and_then(|n| {
                                            let other = who.clone().map(|w| w.1).or_else(|| partner(&n, &mine, &theirs))?;
                                            Some((n, other))
                                        }))
                                    }
                                },
                            }
                        }
                        span { class: "compare-fixed", title: "The pull you opened", PullLine { pull: a_pull.clone() } }
                        span { class: "compare-who-total",
                            if let Some(t) = shown(total_a) { "{t}" }
                        }
                    }
                    div { class: "compare-who-line compare-B",
                        span { class: "compare-swatch" }
                        if let Some(d) = ok.filter(|_| !c.is_dummy) {
                            PlayerPicker {
                                current: who.as_ref().map(|w| w.1.clone()),
                                players: d.b.players.clone(),
                                on_pick: {
                                    let (mine, theirs, who) = (d.b.players.clone(), d.a.players.clone(), who.clone());
                                    move |name: Option<String>| {
                                        focus.set(name.and_then(|n| {
                                            let other = who.clone().map(|w| w.0).or_else(|| partner(&n, &mine, &theirs))?;
                                            Some((other, n))
                                        }))
                                    }
                                },
                            }
                        }
                        PullPicker {
                            current: b_pull.clone(),
                            others: c.others.clone(),
                            on_pick: move |p| {
                                // Another pull has other players
                                focus.set(None);
                                picked_b.set(Some(p));
                            },
                        }
                        span { class: "compare-who-total",
                            if let Some(t) = shown(total_b) { "{t}" }
                            span { class: "compare-who-change {change_class}", "{change_text}" }
                        }
                    }
                }
                match loaded.clone() {
                    // The pickers stay, so another pull can be chosen
                    Err(e) => rsx! { p { class: "hint hint-warning", "{e}" } },
                    Ok(CompareData { a, b }) => {
                        let left = Shown { letter: "A", data: a };
                        let right = Shown { letter: "B", data: b };
                        let start = |d: &CompareSideData| d.window.map_or(0.0, |w| w.start as f64);
                        rsx! {
                            div { class: "compare-toolbar",
                                if !c.is_dummy {
                                    div { class: "filter-pills",
                                        button {
                                            class: if on_replay() { "seg" } else { "seg active" },
                                            onclick: move |_| on_replay.set(false),
                                            "Data"
                                        }
                                        button {
                                            class: if on_replay() { "seg active" } else { "seg" },
                                            onclick: move |_| on_replay.set(true),
                                            "Replay"
                                        }
                                    }
                                }
                                div { class: "filter-pills",
                                    for m in Metric::ALL {
                                        button {
                                            key: "{m.label()}",
                                            class: if metric() == m { "seg active" } else { "seg" },
                                            onclick: move |_| metric.set(m),
                                            "{m.label()}"
                                        }
                                    }
                                }
                                CutControl { cut, a: left.data.timeline.clone(), b: right.data.timeline.clone() }
                            }
                            Strips {
                                a: left.clone(),
                                b: right.clone(),
                                on_phase: move |phase_id| cut.set(CompareCut::Phase { phase_id }),
                            }
                            match (who, sides) {
                                (who, Some((sa, sb))) if on_replay() && !c.is_dummy => rsx! {
                                    ReplayPair { sa, sb, encounter_idx, a: left, b: right, labels: names, who }
                                },
                                (Some((player_a, player_b)), Some((sa, sb))) => rsx! {
                                    PlayerView {
                                        sa, sb, cut: cut(), player_a, player_b,
                                        a: left, b: right, metric: m, labels: names, european,
                                    }
                                },
                                _ => rsx! {
                                    h4 { class: "compare-section", "Players" }
                                    PlayerTable {
                                        a: left.data.clone(), b: right.data.clone(),
                                        metric: m, labels: names.clone(), european,
                                        on_focus: move |pair| focus.set(Some(pair)),
                                    }
                                    if m == Metric::Taken {
                                        TakenTable { a: left.data.clone(), b: right.data.clone(), labels: names.clone(), european }
                                    }
                                    h4 { class: "compare-section", "{m.label()} Over Time" }
                                    LineChart {
                                        a: m.line(&left.data).to_vec(),
                                        b: m.line(&right.data).to_vec(),
                                        start_a: start(&left.data),
                                        start_b: start(&right.data),
                                        label: m.unit(),
                                        names,
                                        european,
                                    }
                                    h4 { class: "compare-section", "Cooldowns" }
                                    Timeline { a: left.clone(), b: right.clone(), on_focus: move |pair| focus.set(Some(pair)) }
                                },
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "modal-overlay", onclick: move |_| on_close.call(()),
            div { class: "modal-content compare-modal", onclick: move |e| e.stop_propagation(),
                div { class: "modal-header",
                    h3 { if is_dummy { "Compare Dummy Parses" } else { "Compare Pulls" } }
                    span { class: "text-muted compare-subject", "{header}" }
                    button { class: "btn btn-close", title: "Close", onclick: move |_| on_close.call(()),
                        i { class: "fa-solid fa-xmark" }
                    }
                }
                div { class: "compare-body", {body} }
            }
        }
    }
}
