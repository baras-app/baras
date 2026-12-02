//! Damage Taken → Defensives: what landed on the selected player while their
//! own defensives were up, one row per set of defensives active at once
//! (overlaps are their own row, so no hit counts twice), against the time
//! with none up. Picking a row compares each incoming ability inside it
//! with the same ability while no defensive was up.

use dioxus::prelude::*;

use baras_types::{DefenseCounts, DefensiveBucket, DefensiveReport, formatting};

use crate::api::{self, TimeRange};
use crate::components::ability_icon::AbilityIcon;
use crate::components::mirror_names::{display_id, display_name};

/// Below either, a row's rates are noise and it is dimmed
const LOW_ATTEMPTS: u32 = 5;
const LOW_SECS: f32 = 3.0;

#[component]
pub fn DefensivesView(
    encounter_idx: Option<u32>,
    time_range: TimeRange,
    duration_secs: f32,
    player: Option<String>,
    european: bool,
) -> Element {
    let mut picked = use_signal(|| None::<Vec<i64>>);
    let queried = player.clone();
    let report = use_resource(use_reactive!(
        |(encounter_idx, time_range, duration_secs, queried)| async move {
            let player = queried?;
            let tr = (time_range.end > 0.0).then_some(time_range);
            api::query_defensive_windows(encounter_idx, &player, tr.as_ref(), duration_secs).await
        }
    ));

    let Some(player) = player else {
        return rsx! { div { class: "uptime-empty", "Pick a player in the sidebar to see what their defensives did" } };
    };
    let loaded = report.read().clone();
    let report: DefensiveReport = match loaded {
        None => return rsx! { div { class: "uptime-empty", span { class: "loading-late", "Loading…" } } },
        Some(r) => r.unwrap_or_default(),
    };
    if report.defensives.is_empty() {
        return rsx! { div { class: "uptime-empty", "{player} had no defensive up in this range" } };
    }

    let eu = european;
    let baseline = report.buckets.iter().find(|b| b.effect_ids.is_empty());
    let mut whole = Totals::default();
    for b in &report.buckets {
        whole.add(b);
    }
    let picked_ids = picked();
    let picked_bucket = report
        .buckets
        .iter()
        .find(|b| !b.effect_ids.is_empty() && Some(&b.effect_ids) == picked_ids.as_ref());

    // A bucket's defensives as icons and names joined by "+"
    let set_label = |ids: &[i64]| {
        if ids.is_empty() {
            return rsx! { span { class: "dcd-none", "None up" } };
        }
        rsx! {
            span { class: "name-with-icon",
                for (i, d) in ids.iter().filter_map(|id| report.defensives.iter().find(|d| d.effect_id == *id)).enumerate() {
                    if i > 0 { span { class: "dcd-plus", "+" } }
                    AbilityIcon { ability_id: display_id(d.effect_id), fallback_id: Some(d.ability_id), size: 18 }
                    span {
                        class: "name-text",
                        title: "{d.uses} used, up {formatting::format_duration_f32(d.secs)}",
                        "{display_name(d.effect_id, &d.name)}"
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "uptime-view",
            div { class: "uptime-toolbar",
                span { class: "uptime-title", "Hits on " strong { "{player}" } " by the defensives they had up" }
            }
            div { class: "overview-table-box",
                table { class: "analysis-table dcd-table",
                    thead {
                        tr {
                            th { class: "name-col", "Defensives up" }
                            th { class: "num", title: "Times pressed (single defensives)", "Uses" }
                            th { class: "num", "Time" }
                            th { class: "num", title: "Attacks that landed", "Hits" }
                            th { class: "num", title: "Landed hits per second", "Hits/s" }
                            th { class: "num", title: "Damage taken per second", "DTPS" }
                            th { class: "num", title: "Damage per landed hit", "Avg hit" }
                            th { class: "num", title: "Melee/ranged attacks missed, dodged, parried or deflected", "Avoid M/R" }
                            th { class: "num", title: "Force/tech attacks resisted", "Resist F/T" }
                            th { class: "num", title: "Landed hits shielded", "Shield" }
                            th { class: "num", "Absorbed" }
                            // TODO: a "Reflected" column (damage reflected while the set was up): one more sum in the query
                        }
                    }
                    tbody {
                        // Overlaps nothing hit during say nothing; their time still counts in the total
                        for b in report.buckets.iter().filter(|b| b.effect_ids.is_empty() || b.total.attempts > 0) {
                            {
                                let ids = b.effect_ids.clone();
                                let is_base = ids.is_empty();
                                let is_picked = !is_base && picked_ids.as_ref() == Some(&ids);
                                let low = b.total.attempts < LOW_ATTEMPTS || b.secs < LOW_SECS;
                                let uses = match ids.as_slice() {
                                    [id] => report.defensives.iter().find(|d| d.effect_id == *id).map_or(0, |d| d.uses).to_string(),
                                    _ => "—".to_string(),
                                };
                                rsx! {
                                    tr {
                                        class: format!("dcd-row{}{}{}", if is_base { " base" } else { "" }, if is_picked { " picked" } else { "" }, if low { " low" } else { "" }),
                                        title: if low { "Few hits or little time: the rates are not reliable" } else { "" },
                                        onclick: move |_| if !is_base {
                                            let same = picked.peek().as_ref() == Some(&ids);
                                            picked.set((!same).then(|| ids.clone()));
                                        },
                                        td { class: "name-col", {set_label(&b.effect_ids)} }
                                        td { class: "num", "{uses}" }
                                        {stat_cells(&Totals::of(b), eu)}
                                    }
                                }
                            }
                        }
                        tr { class: "dcd-row total",
                            td { class: "name-col", "Whole fight" }
                            td { class: "num" }
                            {stat_cells(&whole, eu)}
                        }
                    }
                }
            }
            if let Some(b) = picked_bucket {
                {ability_compare(b, baseline, set_label(&b.effect_ids), eu)}
            } else {
                div { class: "uptime-empty", "Click a row to compare each incoming ability against the time with no defensive up" }
            }
        }
    }
}

/// One table row's numbers: a bucket, or every bucket added up
#[derive(Default)]
struct Totals {
    secs: f32,
    total: DefenseCounts,
    mr: DefenseCounts,
    ft: DefenseCounts,
}

impl Totals {
    fn of(b: &DefensiveBucket) -> Self {
        let mut t = Self::default();
        t.add(b);
        t
    }

    fn add(&mut self, b: &DefensiveBucket) {
        self.secs += b.secs;
        self.total.add(&b.total);
        self.mr.add(&b.melee_ranged);
        self.ft.add(&b.force_tech);
    }
}

fn pct(p: Option<f64>, eu: bool) -> String {
    p.map_or_else(|| "—".to_string(), |p| formatting::format_pct(p, eu))
}

fn amount(n: Option<f64>, eu: bool) -> String {
    n.filter(|n| *n > 0.0)
        .map_or_else(|| "—".to_string(), |n| formatting::format_compact_f64(n, eu))
}

fn stat_cells(t: &Totals, eu: bool) -> Element {
    let per_sec = |n: f64| (t.secs > 0.0).then(|| n / t.secs as f64);
    let (mr, ft) = (&t.mr, &t.ft);
    rsx! {
        td { class: "num", "{formatting::format_duration_f32(t.secs)}" }
        td { class: "num", "{t.total.hits()}" }
        td { class: "num",
            {per_sec(t.total.hits() as f64).map_or_else(|| "—".to_string(), |n| formatting::format_decimal_f64(n, 2, eu))}
        }
        td { class: "num", {amount(per_sec(t.total.damage), eu)} }
        td { class: "num", {amount(t.total.avg_hit(), eu)} }
        td {
            class: "num",
            title: "Miss {mr.miss} · Dodge {mr.dodge} · Parry {mr.parry} · Deflect {mr.deflect} · Immune {mr.immune} of {mr.attempts}",
            {pct(mr.pct_of_attempts(mr.avoided()), eu)}
        }
        td {
            class: "num",
            title: "{ft.resist} of {ft.attempts}",
            {pct(ft.pct_of_attempts(ft.resist), eu)}
        }
        td { class: "num", title: "{t.total.shielded} of {t.total.hits()}", {pct(t.total.shield_pct(), eu)} }
        td { class: "num", {amount(Some(t.total.absorbed), eu)} }
    }
}

/// `inside` against `base`: green when it went the good way
fn compare_class(inside: Option<f64>, base: Option<f64>, higher_is_better: bool) -> &'static str {
    match (inside, base) {
        (Some(i), Some(b)) if (i - b).abs() < 0.5 => "num",
        (Some(i), Some(b)) if (i > b) == higher_is_better => "num dcd-better",
        (Some(_), Some(_)) => "num dcd-worse",
        _ => "num",
    }
}

/// Each ability that hit during `b`, against the same ability with no defensive up
fn ability_compare(b: &DefensiveBucket, baseline: Option<&DefensiveBucket>, label: Element, eu: bool) -> Element {
    let empty = DefenseCounts::default();
    let base_of = |id: i64| {
        baseline
            .and_then(|base| base.abilities.iter().find(|a| a.ability_id == id))
            .map_or(&empty, |a| &a.counts)
    };
    rsx! {
        div { class: "uptime-toolbar",
            span { class: "uptime-title", "Each ability that hit during " {label} " against the same ability with none up" }
        }
        div { class: "overview-table-box",
            table { class: "analysis-table dcd-table",
                thead {
                    tr {
                        th { class: "name-col", rowspan: 2, "Ability" }
                        th { rowspan: 2, "Type" }
                        th { class: "dcd-group", colspan: 2, "Attempts" }
                        th { class: "dcd-group", colspan: 2, title: "Missed, dodged, parried, deflected, resisted or immune", "Avoided" }
                        th { class: "dcd-group", colspan: 2, title: "Shielded % of landed hits", "Shield" }
                        th { class: "dcd-group", colspan: 3, title: "Damage per landed hit", "Avg hit" }
                    }
                    tr { class: "sub-header",
                        for (i, label) in ["Up", "None", "Up", "None", "Up", "None", "Up", "None", "Change"].into_iter().enumerate() {
                            th {
                                class: if i % 2 == 0 && i < 8 { "num dcd-group" } else { "num" },
                                title: match label { "Up" => "With these defensives up", "None" => "With no defensive up", _ => "" },
                                "{label}"
                            }
                        }
                    }
                }
                tbody {
                    for a in b.abilities.iter() {
                        {
                            let (c, base) = (&a.counts, base_of(a.ability_id));
                            let (avoid, base_avoid) = (c.pct_of_attempts(c.avoided()), base.pct_of_attempts(base.avoided()));
                            let (hit, base_hit) = (c.avg_hit(), base.avg_hit());
                            let delta = hit.zip(base_hit).filter(|(_, b)| *b > 0.0).map(|(h, b)| (h - b) * 100.0 / b);
                            let kind = if a.attack_type.is_empty() { "—" } else { a.attack_type.as_str() };
                            rsx! {
                                tr { class: if c.attempts < LOW_ATTEMPTS { "dcd-row low" } else { "dcd-row" },
                                    td { class: "name-col",
                                        span { class: "name-with-icon",
                                            AbilityIcon { ability_id: display_id(a.ability_id), size: 18 }
                                            span { class: "name-text", "{display_name(a.ability_id, &a.ability_name)}" }
                                        }
                                    }
                                    td { class: "dcd-kind", "{kind}" }
                                    td { class: "num dcd-group", "{c.attempts}" }
                                    td { class: "num dcd-base", "{base.attempts}" }
                                    td { class: format!("{} dcd-group", compare_class(avoid, base_avoid, true)), {pct(avoid, eu)} }
                                    td { class: "num dcd-base", {pct(base_avoid, eu)} }
                                    td { class: format!("{} dcd-group", compare_class(c.shield_pct(), base.shield_pct(), true)), {pct(c.shield_pct(), eu)} }
                                    td { class: "num dcd-base", {pct(base.shield_pct(), eu)} }
                                    td { class: "num dcd-group", {amount(hit, eu)} }
                                    td { class: "num dcd-base", {amount(base_hit, eu)} }
                                    td { class: compare_class(delta, Some(0.0), false),
                                        {delta.map_or_else(|| "—".to_string(), |d| format!("{d:+.0}%"))}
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
