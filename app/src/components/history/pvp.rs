//! PvP Statistics: warzones and arenas kept apart, each with its record and
//! win rate over time (arenas only: two round wins take the match; warzone
//! outcomes are not in the log), personal bests, scoreboard trends, and
//! boards for maps, your disciplines, and the people you play with and
//! against. One fetch of compact match rows;
//! everything here is derived from them locally.

use crate::components::multi_select::{MultiSelect, discipline_entries, plain_entries, toggle_value};
use baras_types::history::keeps;

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::{BackfillEvent, PvpMatchRow};

use super::Backfill;
use super::heatmap::MONTHS;
use super::overview::short_ts;
use super::pvp_bests::PvpBests;
use super::pvp_person::{HeadToHead, PersonSearch};
use super::pvp_trends::PvpTrends;
use super::pvp_winrate::WinRateChart;
use super::scroll::use_paged;
use crate::api;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{ToastSeverity, use_file_opener, use_toast};
use crate::types::UiSessionState;

const TABLE_ID: &str = "hist-pvp-table";
/// Rows shown on the people boards
const PEOPLE: usize = 12;

/// Local filters within the chosen mode. Empty = any.
#[derive(Clone, PartialEq, Default)]
struct PvpFilter {
    characters: Vec<String>,
    maps: Vec<String>,
    /// Discipline names to keep (mirror pairs together); empty = any
    disciplines: Vec<String>,
    servers: Vec<String>,
    /// `YYYY-MM` months to keep; empty = any time
    months: Vec<String>,
    /// Only matches this player was in, on either side
    person: String,
}

impl PvpFilter {
    fn matches(&self, r: &PvpMatchRow) -> bool {
        keeps(&self.characters, &r.character)
            && keeps(&self.maps, &r.map)
            && (self.disciplines.is_empty() || r.discipline.as_ref().is_some_and(|d| self.disciplines.contains(d)))
            && keeps(&self.servers, &r.server)
            && (self.months.is_empty() || r.timestamp.get(..7).is_some_and(|m| self.months.iter().any(|x| x == m)))
            && (self.person.is_empty() || r.players.iter().any(|p| p.name == self.person))
    }

    fn active(&self) -> usize {
        [
            &self.characters,
            &self.maps,
            &self.disciplines,
            &self.servers,
            &self.months,
        ]
        .iter()
        .filter(|v| !v.is_empty())
        .count()
            + usize::from(!self.person.is_empty())
    }
}

/// Months with matches, newest first: ("Nov 2026", ["2026-11"])
fn month_entries(rows: &[&PvpMatchRow]) -> Vec<(String, Vec<String>)> {
    let mut months = distinct(rows.iter().filter_map(|r| r.timestamp.get(..7)));
    months.reverse();
    months
        .into_iter()
        .map(|ym| {
            let name = ym
                .get(5..7)
                .and_then(|m| m.parse::<usize>().ok())
                .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
                .copied()
                .unwrap_or("?");
            (format!("{name} {}", &ym[..4]), vec![ym])
        })
        .collect()
}

fn distinct<'a>(it: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = it.filter(|s| !s.is_empty()).map(str::to_string).collect();
    v.sort();
    v.dedup();
    v
}

/// One board line: how often, and (arenas) the record
#[derive(Clone, PartialEq)]
struct Tally {
    name: String,
    /// Discipline icon file, on the disciplines board
    icon: Option<String>,
    matches: u32,
    wins: u32,
    losses: u32,
}

/// Count matches per key; a match contributes to every key `keys` yields
/// (a map once, every teammate on the field).
fn tally<'a>(rows: &'a [PvpMatchRow], keys: impl Fn(&'a PvpMatchRow) -> Vec<(&'a str, Option<&'a str>)>) -> Vec<Tally> {
    let mut out: Vec<Tally> = Vec::new();
    for r in rows {
        for (k, icon) in keys(r) {
            let t = match out.iter_mut().find(|t| t.name == k) {
                Some(t) => t,
                None => {
                    out.push(Tally {
                        name: k.to_string(),
                        icon: icon.map(str::to_string),
                        matches: 0,
                        wins: 0,
                        losses: 0,
                    });
                    out.last_mut().unwrap()
                }
            };
            t.matches += 1;
            t.wins += u32::from(r.won == Some(true));
            t.losses += u32::from(r.won == Some(false));
        }
    }
    out.sort_by(|a, b| b.matches.cmp(&a.matches).then_with(|| a.name.cmp(&b.name)));
    out
}

fn win_rate(wins: u32, losses: u32) -> Option<u32> {
    (wins + losses > 0).then(|| wins * 100 / (wins + losses))
}

/// Result cell: arenas carry the round score; warzones have no outcome
fn result(r: &PvpMatchRow) -> (String, &'static str) {
    if !r.arena {
        return ("—".into(), "pvp-no-result");
    }
    let (w, l) = r.score();
    match r.won {
        Some(true) => (format!("Win {w}–{l}"), "pull-result kill"),
        Some(false) => (format!("Loss {w}–{l}"), "pull-result wipe"),
        None => (format!("Undecided {w}–{l}"), "pull-result reset"),
    }
}

fn names(r: &PvpMatchRow, friendly: bool) -> Vec<&str> {
    r.players
        .iter()
        .filter(|p| p.friendly == friendly)
        .map(|p| p.name.as_str())
        .collect()
}

fn keyed(names: Vec<&str>) -> Vec<(&str, Option<&str>)> {
    names.into_iter().map(|n| (n, None)).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum PvpSort {
    Date,
    Map,
    Duration,
    Character,
}

#[component]
pub fn PvpTab(european: bool, backfill: Backfill, state: Signal<UiSessionState>) -> Element {
    let opener = use_file_opener();
    let mut toast = use_toast();
    let mut state = state;
    let mut arena = use_signal(|| true);
    let mut filter = use_signal(PvpFilter::default);
    let paged = use_paged("pvp");
    let mut sort_key = use_signal(|| PvpSort::Date);
    let mut sort_desc = use_signal(|| true);
    let mut show_hidden = use_signal(|| false);

    let mut matches = use_resource(|| async move { api::get_pvp_matches().await.unwrap_or_default() });
    // A live match just ended, or a re-scan finished
    use_effect(move || {
        if matches!(*backfill.event.read(), Some(BackfillEvent::Done { .. })) || *backfill.history.read() > 0 {
            matches.restart();
        }
    });

    let all = matches.read().clone().unwrap_or_default();
    let loaded = matches.read().is_some();
    let is_arena = *arena.read();
    let f = filter.read().clone();
    // An arena is whole once either side has its two rounds; warzones have no such signal
    let full_only = is_arena && state.read().history.pvp_full_only;
    // Arena matches are short by nature; the floor is for warzones the game cut short
    let min_secs = if is_arena {
        0
    } else {
        i64::from(state.read().history.pvp_min_secs)
    };
    // The mode scopes everything, filters narrow within it
    let pool: Vec<&PvpMatchRow> = all.iter().filter(|r| r.arena == is_arena).collect();
    // Hidden matches are listed (dimmed) on request but never counted
    let (hidden_rows, rows): (Vec<PvpMatchRow>, Vec<PvpMatchRow>) = pool
        .iter()
        .filter(|r| (!full_only || r.won.is_some()) && r.duration_seconds >= min_secs && f.matches(r))
        .map(|r| (*r).clone())
        .partition(|r| r.hidden);
    let mut listed = rows.clone();
    if show_hidden() {
        listed.extend(hidden_rows);
    }
    let listed_total = listed.len();
    listed.sort_by(|a, b| {
        let ord = match *sort_key.read() {
            PvpSort::Date => a.timestamp.cmp(&b.timestamp),
            PvpSort::Map => a.map.cmp(&b.map),
            PvpSort::Duration => a.duration_seconds.cmp(&b.duration_seconds),
            PvpSort::Character => a.character.cmp(&b.character),
        };
        if *sort_desc.read() { ord.reverse() } else { ord }
    });
    let mut on_sort = move |key: PvpSort| {
        if *sort_key.read() == key {
            sort_desc.toggle();
        } else {
            sort_key.set(key);
            // Names read A–Z first, dates and durations largest first
            sort_desc.set(matches!(key, PvpSort::Date | PvpSort::Duration));
        }
    };
    let sort_class = move |k: PvpSort| {
        if *sort_key.read() != k {
            "sortable-header"
        } else if *sort_desc.read() {
            "sortable-header sorted desc"
        } else {
            "sortable-header sorted asc"
        }
    };

    let characters = distinct(pool.iter().map(|r| r.character.as_str()));
    let maps = distinct(pool.iter().map(|r| r.map.as_str()));
    let disciplines = distinct(pool.iter().filter_map(|r| r.discipline.as_deref()));
    let servers = distinct(pool.iter().map(|r| r.server.as_str()));
    let people = distinct(pool.iter().flat_map(|r| r.players.iter().map(|p| p.name.as_str())));
    let (wz_count, arena_count) = all
        .iter()
        .fold((0, 0), |(w, a), r| if r.arena { (w, a + 1) } else { (w + 1, a) });

    // Value boxes
    let total = rows.len();
    let wins = rows.iter().filter(|r| r.won == Some(true)).count() as u32;
    let losses = rows.iter().filter(|r| r.won == Some(false)).count() as u32;

    let map_board = tally(&rows, |r| vec![(r.map.as_str(), None)]);
    let disc_board = tally(&rows, |r| {
        r.discipline
            .as_deref()
            .map(|d| (d, r.discipline_icon.as_deref()))
            .into_iter()
            .collect()
    });
    let mut mates = tally(&rows, |r| keyed(names(r, true)));
    let mut foes = tally(&rows, |r| keyed(names(r, false)));
    mates.truncate(PEOPLE);
    foes.truncate(PEOPLE);
    let record_rate = win_rate(wins, losses)
        .map(|p| format!("{p} %"))
        .unwrap_or_else(|| "—".into());

    let limit = paged.limit("pvp");

    let mut set = move |apply: fn(&mut PvpFilter, String), v: String| {
        apply(&mut filter.write(), v);
        paged.show_all("");
    };
    // Multi-select change (toolbar list or board click); starts the table over
    let mut pick = move |field: fn(&mut PvpFilter) -> &mut Vec<String>, v: Vec<String>| {
        *field(&mut filter.write()) = v;
        paged.show_all("");
    };
    // Board clicks toggle one value; a discipline brings its mirror, as in the list
    // Compute in its own statement: a `filter.read()` temporary inside the call
    // arguments would outlive into `pick`'s `filter.write()` and panic
    let pick_map = move |name: String| {
        let v = toggle_value(&filter.read().maps, &name, false);
        pick(|f| &mut f.maps, v);
    };
    let pick_disc = move |name: String| {
        let v = toggle_value(&filter.read().disciplines, &name, true);
        pick(|f| &mut f.disciplines, v);
    };
    let pick_person = move |name: String| {
        let v = if filter.read().person == name {
            String::new()
        } else {
            name
        };
        set(|f, v| f.person = v, v);
    };

    rsx! {
        div { class: "pull-history-main pvp-main",
            div { class: "pvp-head",
                div { class: "data-tab-selector pvp-views",
                    button { class: if !is_arena { "data-tab active" } else { "data-tab" }, title: "8-player warzone matches",
                        onclick: move |_| { arena.set(false); filter.set(PvpFilter::default()); },
                        i { class: "fa-solid fa-flag" } " Warzones " span { class: "section-count", "{wz_count}" }
                    }
                    button { class: if is_arena { "data-tab active" } else { "data-tab" }, title: "4-player arena matches, best of three rounds",
                        onclick: move |_| { arena.set(true); filter.set(PvpFilter::default()); },
                        i { class: "fa-solid fa-khanda" } " Arenas " span { class: "section-count", "{arena_count}" }
                    }
                }
                div { class: "history-toolbar",
                    MultiSelect {
                        any_label: "All characters",
                        noun: "characters",
                        entries: plain_entries(&characters),
                        picked: f.characters.clone(),
                        on_change: move |v| pick(|f| &mut f.characters, v),
                    }
                    MultiSelect {
                        any_label: "Any map",
                        noun: "maps",
                        entries: plain_entries(&maps),
                        picked: f.maps.clone(),
                        on_change: move |v| pick(|f| &mut f.maps, v),
                    }
                    MultiSelect {
                        any_label: "Any discipline",
                        noun: "disciplines",
                        title: "Mirror disciplines count as one",
                        entries: discipline_entries(&disciplines),
                        picked: f.disciplines.clone(),
                        on_change: move |v| pick(|f| &mut f.disciplines, v),
                    }
                    if servers.len() > 1 || !f.servers.is_empty() {
                        MultiSelect {
                            any_label: "Any server",
                            noun: "servers",
                            entries: plain_entries(&servers),
                            picked: f.servers.clone(),
                            on_change: move |v| pick(|f| &mut f.servers, v),
                        }
                    }
                    MultiSelect {
                        any_label: "Any time",
                        noun: "months",
                        title: "Only matches in these months",
                        entries: month_entries(&pool),
                        picked: f.months.clone(),
                        on_change: move |v| pick(|f| &mut f.months, v),
                    }
                    PersonSearch { names: people, on_pick: move |name: String| set(|f, v| f.person = v, name) }
                    if !f.person.is_empty() {
                        span { class: "library-day-pick", title: "Only matches with this player on either side",
                            i { class: "fa-solid fa-user" } " {f.person}"
                            button { class: "btn btn-xs btn-ghost", title: "Every player again", onclick: move |_| set(|f, v| f.person = v, String::new()), i { class: "fa-solid fa-xmark" } }
                        }
                    }
                    if is_arena {
                        ToggleSwitch {
                            label: "Full matches only",
                            title: "Hide arenas neither side won two rounds of (timeouts, a quit); remembered across restarts",
                            class: "history-switch",
                            checked: full_only,
                            on_change: move |checked: bool| {
                                state.write().history.pvp_full_only = checked;
                                paged.show_all("");
                                spawn(async move {
                                    if let Err(err) = api::patch_config(|cfg| cfg.pvp_full_matches_only = checked).await {
                                        toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                                    }
                                });
                            },
                        }
                    }
                    if !is_arena {
                        label { class: "history-min-secs", title: "Leave out short warzones, such as ones the game ended early (0 = keep all); remembered across restarts",
                            "Ignore matches under"
                            input {
                                r#type: "number",
                                class: "pull-history-date",
                                min: "0",
                                step: "30",
                                value: "{min_secs}",
                                onchange: move |e| {
                                    let secs = e.value().trim().parse::<u32>().unwrap_or(0);
                                    state.write().history.pvp_min_secs = secs;
                                    paged.show_all("");
                                    spawn(async move {
                                        if let Err(err) = api::patch_config(|cfg| cfg.pvp_min_match_secs = secs).await {
                                            toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                                        }
                                    });
                                },
                            }
                            "s"
                        }
                    }
                    ToggleSwitch {
                        label: "Show hidden",
                        title: "List the matches you hid (dimmed); they stay out of the numbers",
                        class: "history-switch",
                        checked: show_hidden(),
                        on_change: move |checked: bool| show_hidden.set(checked),
                    }
                    button {
                        class: if f.active() > 0 { "btn btn-xs history-clear active" } else { "btn btn-xs history-clear" },
                        disabled: f.active() == 0,
                        title: "Clear filters (X)",
                        "data-shortcut": "x",
                        onclick: move |_| filter.set(PvpFilter::default()),
                        i { class: "fa-solid fa-filter-circle-xmark" } " Clear filters"
                    }
                    span { class: "pull-history-count", "{total} of {pool.len()} matches" }
                }
            }

            if loaded && all.is_empty() {
                div { class: "pvp-empty",
                    i { class: "fa-solid fa-crosshairs" }
                    p { "No PvP matches recorded yet." }
                    p { class: "hint", "Warzones and arenas are picked up from your logs the same way boss pulls are. Logs scanned before this view existed need one re-scan." }
                    button { class: "btn btn-sm", disabled: backfill.running(), onclick: move |_| backfill.start(true),
                        i { class: "fa-solid fa-rotate" } " Scan logs"
                    }
                }
            } else {
                // Arenas lead with the record beside the win rate over time;
                // warzones have no result, so their match count opens the bests row
                if is_arena {
                    div { class: "pvp-top",
                        div { class: "history-cards pvp-stats",
                            div { class: "history-card", div { class: "k", "Matches" } div { class: "v", "{total}" } }
                            div { class: "history-card", title: "Two round wins take the match; matches the rounds did not decide count for neither side",
                                div { class: "k", "Record" }
                                div { class: "v", "{wins}–{losses}" }
                            }
                            div { class: "history-card", title: "Wins over decided matches",
                                div { class: "k", "Win rate" }
                                div { class: "v", "{record_rate}" }
                            }
                        }
                        WinRateChart { rows: rows.clone() }
                    }
                    PvpBests { rows: rows.clone(), european }
                } else {
                    PvpBests { rows: rows.clone(), european,
                        div { class: "history-card", div { class: "k", "Matches" } div { class: "v", "{total}" } }
                    }
                }
                PvpTrends { rows: rows.clone(), european }

                div { class: "pvp-boards",
                    Board { title: "Maps", icon: "fa-solid fa-map", rows: map_board.clone(), record: is_arena, active: f.maps.clone(), on_pick: pick_map }
                    Board { title: "Your disciplines", icon: "fa-solid fa-user-shield", rows: disc_board.clone(), record: is_arena, active: f.disciplines.clone(), on_pick: pick_disc }
                    Board { title: "Played with most", icon: "fa-solid fa-people-group", rows: mates, record: is_arena, active: vec![f.person.clone()], on_pick: pick_person }
                    Board { title: "Played against most", icon: "fa-solid fa-skull-crossbones", rows: foes, record: is_arena, active: vec![f.person.clone()], on_pick: pick_person }
                }

                if !f.person.is_empty() {
                    HeadToHead { person: f.person.clone(), rows: rows.clone(), arena: is_arena }
                }

                div { id: TABLE_ID, class: "pull-history-table-wrap", onscroll: move |_| paged.on_scroll(TABLE_ID, "pvp", listed_total),
                    table { class: "pull-history-table",
                        thead {
                            tr {
                                th { class: sort_class(PvpSort::Date), onclick: move |_| on_sort(PvpSort::Date), "Date" }
                                th { class: sort_class(PvpSort::Map), onclick: move |_| on_sort(PvpSort::Map), "Map" }
                                if is_arena { th { "Result" } }
                                th { class: sort_class(PvpSort::Duration), onclick: move |_| on_sort(PvpSort::Duration), "Duration" }
                                th { class: sort_class(PvpSort::Character), onclick: move |_| on_sort(PvpSort::Character), "Character" }
                                th { "Discipline" }
                                if is_arena {
                                    th { title: "Whole match: either side won two rounds", "Full" }
                                }
                                th { "With" }
                                th { "Against" }
                                th {}
                            }
                        }
                        tbody {
                            for r in listed.iter().take(limit) {
                                {
                                    let (label, class) = result(r);
                                    let path = r.path.clone();
                                    let encounter_id = r.encounter_id;
                                    let with = names(r, true).join(", ");
                                    let (filename, start_ms, is_hidden) = (r.filename.clone(), r.start_ms, r.hidden);
                                    let against = names(r, false).join(", ");
                                    rsx! {
                                        tr { key: "{r.filename}:{r.encounter_id}",
                                            class: match (path.is_some(), is_hidden) {
                                                (true, true) => "run-row pull-hidden",
                                                (true, false) => "run-row",
                                                (false, true) => "pull-hidden",
                                                (false, false) => "",
                                            },
                                            // The whole row opens the match; the action cell keeps its own clicks
                                            onclick: {
                                                let path = path.clone();
                                                move |_| {
                                                    if let Some(path) = path.clone() && !opener.busy() {
                                                        opener.open(path, Some(encounter_id));
                                                    }
                                                }
                                            },
                                            td { {short_ts(&r.timestamp)} }
                                            td { "{r.map}" }
                                            if is_arena { td { span { class: "{class}", "{label}" } } }
                                            td { {formatting::format_duration(r.duration_seconds)} }
                                            td { "{r.character}" }
                                            td {
                                                span { class: "pull-discipline",
                                                    if let Some(icon) = r.role_icon.as_deref().and_then(get_role_icon) {
                                                        img { class: "role-icon", src: *icon, alt: "" }
                                                    }
                                                    if let Some(icon) = r.discipline_icon.as_deref().and_then(get_class_icon) {
                                                        img { class: "discipline-icon", src: *icon, alt: "" }
                                                    }
                                                    {r.discipline.clone().unwrap_or_else(|| "-".into())}
                                                }
                                            }
                                            if is_arena {
                                                td {
                                                    if r.won.is_some() {
                                                        span { class: "pull-result kill", title: "Whole match", i { class: "fa-solid fa-check" } }
                                                    } else {
                                                        span { class: "pvp-no-result", title: "Neither side won two rounds", "Partial" }
                                                    }
                                                }
                                            }
                                            td { class: "people", title: "{with}", "{with}" }
                                            td { class: "people", title: "{against}", "{against}" }
                                            td { onclick: move |e| e.stop_propagation(),
                                                if let Some(path) = path.clone() {
                                                    button {
                                                        class: "btn btn-xs btn-ghost",
                                                        title: "Open in Analysis",
                                                        disabled: opener.busy(),
                                                        onclick: move |_| opener.open(path.clone(), Some(encounter_id)),
                                                        i { class: "fa-solid fa-magnifying-glass-chart" }
                                                    }
                                                } else {
                                                    span { class: "pull-log-missing", title: "Log file no longer on disk", i { class: "fa-solid fa-file-circle-xmark" } }
                                                }
                                                button {
                                                    class: "btn btn-xs btn-ghost",
                                                    title: if is_hidden { "Count this match again" } else { "Hide this match (bugged or misdetected) from the numbers" },
                                                    onclick: move |_| {
                                                        let filename = filename.clone();
                                                        spawn(async move {
                                                            if api::set_pull_hidden(&filename, start_ms, !is_hidden).await.is_ok() {
                                                                matches.restart();
                                                            }
                                                        });
                                                    },
                                                    i { class: if is_hidden { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if limit < listed_total {
                        div { class: "history-more",
                            span { class: "history-more-count", "Showing {limit} of {listed_total}" }
                            button { class: "btn btn-xs", onclick: move |_| paged.show_all("pvp"), "Show all" }
                        }
                    }
                }
            }
        }
    }
}

/// Name, matches, and (arenas) W–L with the rate. With `on_pick`, a row
/// toggles that name as a filter.
#[component]
fn Board(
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
