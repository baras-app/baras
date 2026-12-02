//! Clears summary: per operation and group size, the full clears, fastest
//! clear and timed runs achieved at each tier. Folded from the run list the
//! Operations tab already holds.

use dioxus::prelude::*;

use baras_types::history::RunSummary;

use super::operations::{RunKey, key_of, tier_class};
use super::run_detail::fmt_secs;
use crate::api;

const TIERS: [&str; 3] = ["Story", "Veteran", "Master"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Timing {
    pub(super) secs: i64,
    /// A timed-run tier clocked from the first pull: no start region was logged
    pub(super) approx: bool,
}

#[derive(Clone, PartialEq)]
pub(super) struct Best {
    pub(super) secs: i64,
    approx: bool,
    pub(super) key: RunKey,
    character: String,
    date: String,
}

#[derive(Clone, PartialEq, Default)]
pub(super) struct TierClears {
    clears: u32,
    pub(super) best: Option<Best>,
    /// Over the clears of Best's basis: start-region clocked when any exist
    pub(super) median: Option<Timing>,
    /// Median time in the instance over clears that recorded one
    pub(super) instance_median: Option<i64>,
    times: Vec<Timing>,
    instances: Vec<i64>,
    timed: u32,
    /// The timed-run achievement exists at this tier
    has_timer: bool,
}

/// One operation at one group size, tiers in `TIERS` order
#[derive(Clone, PartialEq)]
pub(super) struct OpClears {
    operation: String,
    size: u8,
    is_flashpoint: bool,
    tiers: [TierClears; 3],
}

/// Operations first, then flashpoints, each by name. Runs in an unrecognised
/// tier are left out.
pub(super) fn summarize(runs: &[&RunSummary]) -> Vec<OpClears> {
    let mut out: Vec<OpClears> = Vec::new();
    for r in runs {
        let Some(t) = TIERS.iter().position(|t| *t == r.tier) else {
            continue;
        };
        let idx = out
            .iter()
            .position(|o| o.operation == r.operation && o.size == r.group_size)
            .unwrap_or_else(|| {
                out.push(OpClears {
                    operation: r.operation.clone(),
                    size: r.group_size,
                    is_flashpoint: r.is_flashpoint,
                    tiers: Default::default(),
                });
                out.len() - 1
            });
        let tier = &mut out[idx].tiers[t];
        tier.has_timer |= r.timer.limit_secs.is_some();
        if !r.cleared {
            continue;
        }
        tier.clears += 1;
        tier.timed += u32::from(r.timer.achieved == Some(true));
        // A clear clocked from the start region beats any clocked from the first pull
        let approx = r.timer.from_first_pull && r.timer.limit_secs.is_some();
        tier.times.push(Timing {
            secs: r.timer.elapsed_secs,
            approx,
        });
        tier.instances.extend(r.instance_secs);
        if tier
            .best
            .as_ref()
            .is_none_or(|b| (approx, r.timer.elapsed_secs) < (b.approx, b.secs))
        {
            tier.best = Some(Best {
                secs: r.timer.elapsed_secs,
                approx,
                key: key_of(r),
                character: r.character.clone(),
                date: r.started.get(..10).unwrap_or(&r.started).to_string(),
            });
        }
    }
    for tier in out.iter_mut().flat_map(|o| o.tiers.iter_mut()) {
        tier.median = median(std::mem::take(&mut tier.times));
        let instances = std::mem::take(&mut tier.instances);
        tier.instance_median = median(
            instances
                .into_iter()
                .map(|secs| Timing { secs, approx: false })
                .collect(),
        )
        .map(|m| m.secs);
    }
    out.sort_by(|a, b| (a.is_flashpoint, &a.operation).cmp(&(b.is_flashpoint, &b.operation)));
    out
}

/// Whether a run's time is clocked the way the clears summary times are
pub(super) fn timing_of(r: &RunSummary) -> Timing {
    Timing {
        secs: r.timer.elapsed_secs,
        approx: r.timer.from_first_pull && r.timer.limit_secs.is_some(),
    }
}

/// The tier a run belongs to in the summary
pub(super) fn tier_of<'a>(rows: &'a [OpClears], r: &RunSummary) -> Option<&'a TierClears> {
    let t = TIERS.iter().position(|t| *t == r.tier)?;
    rows.iter()
        .find(|o| o.operation == r.operation && o.size == r.group_size)
        .map(|o| &o.tiers[t])
}

/// Median over start-region timings when any exist, else over first-pull
/// ones; the lower middle for an even count
fn median(times: Vec<Timing>) -> Option<Timing> {
    let approx = times.iter().all(|t| t.approx);
    let mut secs: Vec<i64> = times.iter().filter(|t| t.approx == approx).map(|t| t.secs).collect();
    secs.sort_unstable();
    let mid = *secs.get((secs.len().max(1) - 1) / 2)?;
    Some(Timing { secs: mid, approx })
}

/// A row opens the operation's run table; a best time opens that run
#[component]
pub(super) fn ClearsTable(
    rows: Vec<OpClears>,
    on_area: EventHandler<String>,
    on_pick: EventHandler<RunKey>,
) -> Element {
    let mut size = use_signal(|| 8u8);
    // Difficulties shown, in `TIERS` order; saved like the lockout matrix's picks
    let mut tiers = use_signal(|| [true; TIERS.len()]);
    use_future(move || async move {
        if let Some(cfg) = api::get_config().await
            && cfg.clears_tiers.iter().any(|on| *on)
        {
            tiers.set(cfg.clears_tiers);
        }
    });
    let on = *tiers.read();
    let mut sizes: Vec<u8> = rows.iter().map(|o| o.size).collect();
    sizes.sort_unstable();
    sizes.dedup();
    let picked = *size.read();
    let shown = if sizes.contains(&picked) {
        picked
    } else {
        sizes.first().copied().unwrap_or(8)
    };
    rsx! {
        div { class: "pull-history-header",
            div { class: "pull-history-title",
                h3 { "Clears" }
                span { class: "pull-history-operation", "Full clears and fastest time · Click a row for its runs" }
            }
            if sizes.len() > 1 {
                div { class: "filter-pills", title: "Group size",
                    for s in sizes {
                        button {
                            class: if s == shown { "seg active size" } else { "seg size" },
                            onclick: move |_| size.set(s),
                            if s == 0 { "Other" } else { "{s}-man" }
                        }
                    }
                }
            }
            div { class: "filter-pills", title: "Difficulties shown",
                for (i, t) in TIERS.into_iter().enumerate() {
                    button {
                        class: if on[i] { "seg active" } else { "seg" },
                        onclick: move |_| {
                            let mut next = on;
                            next[i] = !next[i];
                            // Never an empty table: the last one stays on
                            if next.iter().any(|on| *on) {
                                tiers.set(next);
                                spawn(async move {
                                    if let Some(mut cfg) = api::get_config().await {
                                        cfg.clears_tiers = next;
                                        let _ = api::update_config(&cfg).await;
                                    }
                                });
                            }
                        },
                        "{t}"
                    }
                }
            }
        }
        div { class: "pull-history-table-wrap clears-wrap",
            table { class: "pull-history-table clears-table",
                thead {
                    tr {
                        th { rowspan: "2", class: "clears-op", "Operation" }
                        for t in TIERS.into_iter().enumerate().filter(|(i, _)| on[*i]).map(|(_, t)| t) {
                            th { colspan: "3", class: "clears-group", span { class: "{tier_class(t)}", "{t}" } }
                        }
                        th { rowspan: "2", class: "clears-timed", title: "Timed-run achievements earned", "Timer" }
                    }
                    tr {
                        for _ in on.iter().filter(|on| **on) {
                            th { class: "clears-count", "Clears" }
                            th { class: "clears-median", title: "Median clear time", "Median" }
                            th { class: "clears-time", "Best" }
                        }
                    }
                }
                tbody {
                    for o in rows.iter().filter(|o| o.size == shown) {
                        {
                            let op = o.operation.clone();
                            let timed: u32 = o.tiers.iter().map(|t| t.timed).sum();
                            rsx! {
                                tr { key: "{o.operation}", class: "run-row", onclick: move |_| on_area.call(op.clone()),
                                    td { class: "clears-op", "{o.operation}" }
                                    for t in o.tiers.iter().zip(on).filter(|(_, on)| *on).map(|(t, _)| t) {
                                        td { class: "clears-count",
                                            if t.clears > 0 { "{t.clears}" }
                                        }
                                        td { class: "clears-median",
                                            if let Some(m) = t.median {
                                                span { title: if m.approx { "Clocked from the first pull" } else { "" },
                                                    if m.approx { "~" }
                                                    {fmt_secs(m.secs)}
                                                }
                                            }
                                        }
                                        td { class: "clears-time",
                                            if let Some(b) = &t.best {
                                                {
                                                    let key = b.key.clone();
                                                    let note = if b.approx { " · clocked from the first pull" } else { "" };
                                                    rsx! {
                                                        span {
                                                            class: "clears-best",
                                                            title: "{b.character} · {b.date}{note}",
                                                            onclick: move |e| {
                                                                e.stop_propagation();
                                                                on_pick.call(key.clone());
                                                            },
                                                            if b.approx { "~" }
                                                            {fmt_secs(b.secs)}
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    td { class: "clears-timed",
                                        if timed > 0 {
                                            span { class: "run-badge timer-ok", "{timed}" }
                                        } else if o.tiers.iter().any(|t| t.has_timer) {
                                            "0"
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

#[cfg(test)]
mod tests {
    use super::*;

    fn t(secs: i64, approx: bool) -> Timing {
        Timing { secs, approx }
    }

    #[test]
    fn instance_median_over_clears() {
        let run = |instance_secs, cleared| RunSummary {
            operation: "Op".into(),
            tier: "Master".into(),
            group_size: 8,
            cleared,
            instance_secs,
            ..Default::default()
        };
        let runs = [
            run(Some(300), true),
            run(Some(100), true),
            run(None, true),
            run(Some(50), false),
        ];
        let refs: Vec<&RunSummary> = runs.iter().collect();
        let rows = summarize(&refs);
        assert_eq!(rows[0].tiers[2].instance_median, Some(100));
    }

    #[test]
    fn median_odd_even_and_basis() {
        assert_eq!(median(vec![]), None);
        assert_eq!(
            median(vec![t(30, false), t(10, false), t(20, false)]),
            Some(t(20, false))
        );
        assert_eq!(
            median(vec![t(40, false), t(10, false), t(30, false), t(20, false)]),
            Some(t(20, false))
        );
        // Start-region clears win over first-pull ones
        assert_eq!(median(vec![t(5, true), t(50, false), t(1, true)]), Some(t(50, false)));
        assert_eq!(median(vec![t(5, true), t(1, true)]), Some(t(1, true)));
    }
}
