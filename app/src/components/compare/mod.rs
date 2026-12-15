//! Compare pop-up: two pulls of one boss, or one player of each, lined up
//! over a matching window. Either side's pull can be picked; the first starts
//! as the one that was opened. One column: who is compared, the controls, then the data.

mod challenges;
mod charts;
mod crits;
mod deaths;
mod metric;
mod navigator;
mod numbers;
mod pick_list;
mod picker;
mod player;
mod replay;
mod rotation;
mod timeline;

use std::ops::Deref;
use std::rc::Rc;

use dioxus::prelude::*;

use baras_types::{
    CompareCut, CompareFilter, ComparePull, CompareSide, CompareSideData, RaidOverviewRow, default_b, default_patches,
    pair_players,
};

use crate::api;
use crate::components::ability_naming::AbilityNamingPills;
use crate::components::history::short_ts;
use crate::components::mirror_names;
use crate::components::{ItemRatings, provide_item_ratings};
use crate::theme::ActiveTheme;
use challenges::ChallengesView;
use charts::OverTime;
use deaths::Deaths;
use metric::{Metric, MetricTitle};
use navigator::{CutBar, Strips};
use numbers::{PlayerTable, TakenTable};
use picker::{PlayerPicker, PullPicker};
use player::PlayerView;
use replay::{ReplayCache, ReplayPair};
use timeline::Timeline;

/// What the pop-up was opened on
#[derive(Clone, PartialEq)]
pub enum Opened {
    /// An encounter of the open log
    Encounter(u32),
    /// A pull from History, by its log's file name and start
    Pull { filename: String, start_ms: i64 },
}

/// Opens the pop-up on an encounter of the open log or a pull from History
#[derive(Clone, Copy)]
pub struct CompareCtl(Signal<Option<Opened>>);

impl CompareCtl {
    pub fn open(mut self, encounter_idx: u32) {
        self.0.set(Some(Opened::Encounter(encounter_idx)));
    }

    pub fn open_pull(mut self, filename: String, start_ms: i64) {
        self.0.set(Some(Opened::Pull { filename, start_ms }));
    }
}

pub fn use_compare_provider() -> CompareCtl {
    use_context_provider(|| CompareCtl(Signal::new(None)))
}

/// What the pop-up shows under the controls
#[derive(Clone, Copy, PartialEq)]
enum View {
    Data,
    /// The maps instead of the numbers; their data loads when first shown
    Replay,
    /// Boss challenges both pulls have, as stored
    Challenges,
}

/// Loaded data as a prop: equal only to itself, so it is never compared or cloned deeply
pub(super) struct Shared<T>(pub Rc<T>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Rc::new(value))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// One side as shown: the class that carries its color, and its numbers
#[derive(Clone, PartialEq)]
pub(super) struct Shown {
    pub letter: &'static str,
    pub data: Shared<CompareSideData>,
}

#[component]
pub fn CompareHost(european: bool) -> Element {
    let mut open = use_context::<CompareCtl>().0;
    let Some(opened) = open() else { return rsx! {} };
    let key = match &opened {
        Opened::Encounter(idx) => format!("e{idx}"),
        Opened::Pull { filename, start_ms } => format!("{filename}:{start_ms}"),
    };
    rsx! {
        CompareModal { key: "{key}", opened, european, on_close: move |_| open.set(None) }
    }
}

/// What each side is called in column heads and legends: the players when
/// they differ, else the pulls ("Pull 2", or the day or time across logs)
fn labels(a: &ComparePull, b: &ComparePull, who: Option<&(String, String)>) -> (String, String) {
    if let Some((pa, pb)) = who
        && pa != pb
    {
        return (pa.clone(), pb.clone());
    }
    // Numbered within a night: one log can hold two nights of the same boss
    if a.row.filename == b.row.filename && a.run == b.run {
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

/// The player `name` is paired with on the other side, else that side's top
/// player in the same role, else its top player; ranked by the shown metric
fn partner(name: &str, mine: &[RaidOverviewRow], theirs: &[RaidOverviewRow], m: Metric) -> Option<String> {
    let paired = pair_players(mine, theirs, |r| m.of(r))
        .into_iter()
        .find_map(|(i, j, _)| (mine[i?].name == name).then_some(j));
    if let Some(found) = paired {
        return found.map(|j| theirs[j].name.clone());
    }
    let role = mine.iter().find(|r| r.name == name).map(|r| &r.role_icon);
    let top = |same_role: bool| {
        theirs
            .iter()
            .filter(|r| r.entity_type == "Player" && (!same_role || Some(&r.role_icon) == role))
            .max_by(|x, y| m.of(x).total_cmp(&m.of(y)))
            .map(|r| r.name.clone())
    };
    top(true).or_else(|| top(false))
}

/// The focused pair as the loaded pulls have it: a name a pull lacks is
/// re-paired from the other side, so picking another pull keeps the player
fn resolve(
    focus: Option<(String, String)>,
    a: &[RaidOverviewRow],
    b: &[RaidOverviewRow],
    m: Metric,
) -> Option<(String, String)> {
    let (fa, fb) = focus?;
    let has = |rows: &[RaidOverviewRow], n: &str| rows.iter().any(|r| r.entity_type == "Player" && r.name == n);
    match (has(a, &fa), has(b, &fb)) {
        (true, true) => Some((fa, fb)),
        (true, false) => partner(&fa, a, b, m).map(|o| (fa, o)),
        (false, true) => partner(&fb, b, a, m).map(|o| (o, fb)),
        (false, false) => None,
    }
}

/// One framed part of the pop-up, under an optional title
#[component]
pub(super) fn Card(#[props(default)] title: Option<String>, children: Element) -> Element {
    rsx! {
        section { class: "compare-card",
            if let Some(t) = title {
                h4 { class: "compare-section", "{t}" }
            }
            {children}
        }
    }
}

#[component]
fn CompareModal(opened: Opened, european: bool, on_close: EventHandler<()>) -> Element {
    // Every name here passes its own side's rating: none comes from a view behind the pop-up
    provide_item_ratings(ItemRatings::default);
    let candidates = use_resource(move || {
        let opened = opened.clone();
        async move {
            let found = match opened {
                Opened::Encounter(idx) => api::compare_candidates(None, None, Some(idx)).await,
                Opened::Pull { filename, start_ms } => {
                    api::compare_candidates(Some(&filename), Some(start_ms), None).await
                }
            };
            found.map(Shared::new)
        }
    });
    // Each side's pick; None is the opened pull (A) and the previous attempt (B)
    let mut picked_a = use_signal(|| None::<ComparePull>);
    let mut picked_b = use_signal(|| None::<ComparePull>);
    // Narrows both pickers' lists; per pop-up
    let mut pick_filter = use_signal(CompareFilter::default);
    // Bests from another major patch compare unlike fights: start on the opened pull's
    use_effect(move || {
        if let Some(Ok(c)) = &*candidates.read() {
            pick_filter.write().patches = default_patches(c);
        }
    });
    let mut cut = use_signal(CompareCut::default);
    let metric = use_signal(|| Metric::Damage);
    let mut view = use_signal(|| View::Data);
    // The player of each pull being compared; None is the whole raid
    let mut focus = use_signal(|| None::<(String, String)>);
    // B's player was picked by hand: another B pull keeps them where it can
    let mut b_chosen = use_signal(|| false);
    // Start of the player view's rotation window, in seconds into the compared windows
    let mut rot_at = use_signal(|| 0.0f32);
    let replay_cache: ReplayCache = use_signal(|| None);
    // Another player, pull or window starts the rotation at its beginning
    use_effect(move || {
        let _ = (focus(), picked_a(), picked_b(), cut());
        rot_at.set(0.0);
    });
    // Mirror pairs line up a Sage's abilities with a Sorcerer's
    mirror_names::ensure_loaded();
    // B's color is worked out from the theme's accent at render: reading the
    // theme subscribes this render, so a theme change recolors B with A
    if let Some(ActiveTheme(t)) = try_use_context::<ActiveTheme>() {
        let _ = t();
    }

    let data = use_resource(move || {
        let found = candidates.read().clone();
        let (picked_a, picked_b) = (picked_a(), picked_b());
        let cut = cut();
        async move {
            let c = found?.ok()?;
            let a = picked_a.unwrap_or(c.a.clone());
            let b = picked_b.or_else(|| default_b(&c))?;
            let (sa, sb) = (CompareSide::of(&a.row)?, CompareSide::of(&b.row)?);
            let loaded = api::compare_pulls(&sa, &sb, &cut).await;
            Some((a, b, loaded.map(|d| (Shared::new(d.a), Shared::new(d.b)))))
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

    // Set once the loaded pulls show one player of each
    let mut focused = false;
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
        (Some(Ok(c)), None | Some(None)) => {
            // A pull of another log reads that whole log first, which takes a moment
            let opened = &c.a.row.filename;
            let other = [picked_a(), picked_b().or_else(|| default_b(c))]
                .into_iter()
                .flatten()
                .find(|p| &p.row.filename != opened);
            let what = match other {
                Some(p) => format!("Reading the Log of {}...", picker::day(&p.row.timestamp)),
                None => "Loading...".into(),
            };
            rsx! { div { class: "empty-state-guidance text-muted", "{what}" } }
        }
        (Some(Ok(c)), Some(Some((a_pull, b_pull, loaded)))) => {
            let sides = CompareSide::of(&a_pull.row).zip(CompareSide::of(&b_pull.row));
            let ok = loaded.as_ref().ok();
            let m = metric();
            // A dummy parse has one player: always that character against the other parse's
            let who = if c.is_dummy {
                Some((a_pull.row.character.clone(), b_pull.row.character.clone()))
            } else {
                ok.and_then(|(da, db)| resolve(focus(), &da.players, &db.players, m))
            };
            focused = !c.is_dummy && who.is_some();
            let names = labels(a_pull, b_pull, who.as_ref());
            let loggers = (a_pull.row.character.clone(), b_pull.row.character.clone());
            // The opened character's own bests, unless another player is the one compared
            let opener = &c.a.row.character;
            let show_mine = |side: Option<&String>| side.is_none_or(|n| n == opener);
            // What each picker shows and keeps off the other side: the picks
            // themselves, not the loaded data, which still holds the last pair
            // while a pick loads
            let pick_a = picked_a().unwrap_or(c.a.clone());
            let pick_b = picked_b().or_else(|| default_b(c)).unwrap_or(b_pull.clone());
            rsx! {
                // Who is compared: one line per side
                div { class: "compare-who compare-card",
                    div { class: "compare-who-line compare-A",
                        span { class: "compare-swatch" }
                        if let Some((da, db)) = ok.filter(|_| !c.is_dummy) {
                            PlayerPicker {
                                current: who.as_ref().map(|w| w.0.clone()),
                                players: da.players.clone(),
                                ratings: da.item_ratings.clone(),
                                // A's player leads: B gets their partner, never the last one's
                                on_pick: {
                                    let (mine, theirs) = (da.players.clone(), db.players.clone());
                                    move |name: Option<String>| {
                                        b_chosen.set(false);
                                        focus.set(name.and_then(|n| {
                                            let other = partner(&n, &mine, &theirs, m)?;
                                            Some((n, other))
                                        }))
                                    }
                                },
                            }
                        }
                        PullPicker {
                            current: pick_a.clone(),
                            candidates: c.clone(),
                            other: pick_b.clone(),
                            show_mine: show_mine(who.as_ref().filter(|_| !c.is_dummy).map(|w| &w.0)),
                            filter: pick_filter,
                            // The focused player stays; resolve re-pairs them on load
                            on_pick: move |p| picked_a.set(Some(p)),
                        }
                    }
                    div { class: "compare-who-line compare-B",
                        span { class: "compare-swatch" }
                        if let Some((da, db)) = ok.filter(|_| !c.is_dummy) {
                            PlayerPicker {
                                current: who.as_ref().map(|w| w.1.clone()),
                                players: db.players.clone(),
                                ratings: db.item_ratings.clone(),
                                // Picking B's player keeps A's, so two different people can be compared
                                on_pick: {
                                    let (mine, theirs, who) = (db.players.clone(), da.players.clone(), who.clone());
                                    move |name: Option<String>| {
                                        b_chosen.set(name.is_some());
                                        focus.set(name.and_then(|n| {
                                            let other = who.clone().map(|w| w.0).or_else(|| partner(&n, &mine, &theirs, m))?;
                                            Some((other, n))
                                        }))
                                    }
                                },
                            }
                        }
                        PullPicker {
                            current: pick_b.clone(),
                            candidates: c.clone(),
                            other: pick_a.clone(),
                            show_mine: show_mine(who.as_ref().filter(|_| !c.is_dummy).map(|w| &w.1)),
                            filter: pick_filter,
                            on_pick: move |p| {
                                // A's player against themselves where the new pull has them, else their
                                // partner; a B player picked by hand stays where the new pull has them
                                if !b_chosen()
                                    && let Some((a_name, _)) = focus()
                                {
                                    focus.set(Some((a_name.clone(), a_name)));
                                }
                                picked_b.set(Some(p));
                            },
                        }
                    }
                }
                match loaded.clone() {
                    // The pickers stay, so another pull can be chosen
                    Err(e) => rsx! { p { class: "hint hint-warning", "{e}" } },
                    Ok((a, b)) => {
                        let left = Shown { letter: "A", data: a };
                        let right = Shown { letter: "B", data: b };
                        let start = |d: &CompareSideData| d.window.map_or(0.0, |w| w.start as f64);
                        let has_challenges = left
                            .data
                            .challenges
                            .iter()
                            .any(|x| right.data.challenges.iter().any(|y| y.name == x.name));
                        // Another pair of pulls may share no challenge: back to the data
                        let v = match view() {
                            View::Challenges if !has_challenges => View::Data,
                            v => v,
                        };
                        let tab = |t: View| if v == t { "data-tab active" } else { "data-tab" };
                        rsx! {
                            Card {
                            // What is shown: the views, and the way back from one player to the raid
                            if !c.is_dummy {
                                div { class: "data-tab-selector compare-views",
                                    button {
                                        class: tab(View::Data),
                                        onclick: move |_| view.set(View::Data),
                                        i { class: "fa-solid fa-table-list" }
                                        " Data"
                                    }
                                    button {
                                        class: tab(View::Replay),
                                        onclick: move |_| view.set(View::Replay),
                                        i { class: "fa-solid fa-map-location-dot" }
                                        " Replay"
                                    }
                                    if has_challenges {
                                        button {
                                            class: tab(View::Challenges),
                                            onclick: move |_| view.set(View::Challenges),
                                            i { class: "fa-solid fa-trophy" }
                                            " Challenges"
                                        }
                                    }
                                }
                            }
                            // How it is counted; challenges are compared as stored
                            if v != View::Challenges {
                            div { class: "compare-toolbar",
                                CutBar { cut, a: left.data.timeline.clone(), b: right.data.timeline.clone() }
                                if v == View::Data {
                                    div { class: "compare-ctl compare-ctl-end",
                                        span { class: "compare-ctl-label", "Names" }
                                        AbilityNamingPills {}
                                    }
                                }
                            }
                            Strips {
                                a: left.clone(),
                                b: right.clone(),
                                // In the player view the strips move the rotation's window
                                scrub: (who.is_some() && v == View::Data).then_some(rot_at),
                                picked: match cut() {
                                    CompareCut::Phase { phase_id, instance, .. } => Some((phase_id, instance)),
                                    CompareCut::WholePull | CompareCut::UpTo { .. } => None,
                                },
                                // The picked phase again goes back to the whole pulls
                                on_phase: move |(phase_id, instance): (String, i64)| {
                                    let same = matches!(
                                        cut(),
                                        CompareCut::Phase { phase_id: ref p, instance: n, .. } if *p == phase_id && n == instance
                                    );
                                    cut.set(if same {
                                        CompareCut::WholePull
                                    } else {
                                        CompareCut::Phase { phase_id, instance, up_to: None }
                                    });
                                },
                            }
                            }
                            }
                            match (who, sides) {
                                (who, _) if v == View::Challenges => rsx! {
                                    ChallengesView { a: left, b: right, labels: names, focus: who, european }
                                },
                                (who, Some((sa, sb))) if v == View::Replay && !c.is_dummy => rsx! {
                                    ReplayPair { sa, sb, area_id: c.a.row.area_id, area: c.a.row.operation.clone(), boss: c.a.row.boss.clone(), a: left, b: right, labels: names, who, cache: replay_cache }
                                },
                                (Some((player_a, player_b)), Some((sa, sb))) => rsx! {
                                    PlayerView {
                                        sa, sb, cut: cut(), player_a, player_b,
                                        a: left, b: right, metric, labels: names, european, at: rot_at,
                                        is_dummy: c.is_dummy,
                                    }
                                },
                                _ => rsx! {
                                    Card {
                                    MetricTitle { prefix: "Players by", metric }
                                    PlayerTable {
                                        a: left.data.clone(), b: right.data.clone(),
                                        metric: m, labels: names.clone(), loggers: loggers.clone(), european,
                                        on_focus: move |pair| {
                                            b_chosen.set(false);
                                            focus.set(Some(pair));
                                        },
                                    }
                                    if m == Metric::Taken {
                                        TakenTable { a: left.data.clone(), b: right.data.clone(), labels: names.clone(), european }
                                    }
                                    }
                                    Deaths { a: left.clone(), b: right.clone(), labels: names.clone() }
                                    if let (Some(la), Some(lb)) = (m.line(&left.data.lines), m.line(&right.data.lines)) {
                                        Card { title: "{m.label()} Over Time",
                                            OverTime {
                                                a: la.to_vec(),
                                                b: lb.to_vec(),
                                                start_a: start(&left.data),
                                                start_b: start(&right.data),
                                                metric: m,
                                                names,
                                                european,
                                            }
                                        }
                                    }
                                    Card { title: "Cooldowns",
                                    Timeline { a: left.clone(), b: right.clone(), loggers: loggers.clone(), metric: m, on_focus: move |pair| {
                                        b_chosen.set(false);
                                        focus.set(Some(pair));
                                    } }
                                    }
                                },
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        // Closed by its button or Escape: a stray click beside it keeps the comparison
        div { class: "modal-overlay",
            div { class: "modal-content compare-modal",
                // B's color comes from the theme's accent, which CSS here cannot turn
                style: "--compare-b: {charts::side_colors().1}",
                div { class: "modal-header",
                    h3 { if is_dummy { "Compare Dummy Parses" } else { "Compare Pulls" } }
                    span { class: "text-muted", "{header}" }
                    // From one player of each pull back to everyone
                    if focused {
                        button {
                            class: "btn btn-sm compare-back",
                            title: "Back to every player of both pulls",
                            onclick: move |_| focus.set(None),
                            i { class: "fa-solid fa-arrow-left" }
                            " Whole Raid"
                        }
                    }
                    button { class: "btn btn-close", title: "Close", "data-esc-close": true, onclick: move |_| on_close.call(()),
                        i { class: "fa-solid fa-xmark" }
                    }
                }
                div { class: "compare-body", {body} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::history::PullRow;

    fn pull(run: u32, number: u16, ts: &str) -> ComparePull {
        ComparePull {
            row: PullRow {
                filename: "log.txt".into(),
                timestamp: ts.into(),
                ..Default::default()
            },
            number,
            of: 5,
            run: Some(run),
        }
    }

    fn player(name: &str, role: &str, dps: f64, ehps: f64) -> RaidOverviewRow {
        RaidOverviewRow {
            name: name.into(),
            entity_type: "Player".into(),
            role_icon: Some(role.into()),
            dps,
            ehps,
            ..Default::default()
        }
    }

    #[test]
    fn focused_player_survives_another_pull() {
        let a = [player("Me", "healer", 1.0, 9.0)];
        // Same player in the new pull: kept
        let b = [player("Tank", "tank", 5.0, 0.0), player("Me", "healer", 1.0, 8.0)];
        let focus = Some(("Me".to_string(), "Me".to_string()));
        assert_eq!(resolve(focus.clone(), &a, &b, Metric::Damage), focus);
        // Absent: the top healer by the shown metric, not the top DPS
        let b = [
            player("Tank", "tank", 5.0, 0.0),
            player("Low", "healer", 3.0, 2.0),
            player("High", "healer", 1.0, 7.0),
        ];
        let got = resolve(Some(("Me".into(), "Gone".into())), &a, &b, Metric::Healing);
        assert_eq!(got, Some(("Me".into(), "High".into())));
    }

    #[test]
    fn two_runs_in_one_log_are_told_apart() {
        let (a, b) = labels(
            &pull(0, 3, "2026-12-11T19:10:00"),
            &pull(1, 3, "2026-12-11T22:40:00"),
            None,
        );
        assert_ne!(a, b);
    }
}
