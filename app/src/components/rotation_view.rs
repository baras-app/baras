//! Rotation visualization component.
//!
//! Displays ability rotation cycles split by an anchor ability,
//! with GCD abilities in a horizontal row and off-GCD weaves stacked above.

use dioxus::prelude::*;

use crate::api;
use crate::api::{RotationAnalysis, TimeRange};
use crate::components::ability_icon::AbilityIcon;
use crate::components::ability_naming::AbilityNamingPills;
use crate::components::mirror_names::{display_id, display_name};
use baras_types::formatting;
use baras_types::{ChannelOutcome, ChannelPress, GcdSummary, RotationCycle};

#[derive(Props, Clone, PartialEq)]
pub struct RotationViewProps {
    pub encounter_idx: Option<u32>,
    pub time_range: TimeRange,
    pub selected_source: Option<String>,
    /// Shared anchor ability signal (persists across encounters)
    pub selected_anchor: Signal<Option<i64>>,
    /// Optional callback to update the parent's time range (e.g. from context menu)
    #[props(default)]
    pub on_range_change: Option<EventHandler<TimeRange>>,
    /// European number format (swaps `.` and `,`)
    #[props(default)]
    pub european: bool,
}

#[component]
pub fn RotationView(props: RotationViewProps) -> Element {
    let eu = props.european;
    let format_number = move |value: f64| formatting::format_compact_f64(value, eu);
    let format_pct = move |count: i64, total: i64| formatting::format_pct_ratio(count, total, eu);

    let mut available_abilities = use_signal(Vec::<(i64, String)>::new);
    let mut selected_anchor = props.selected_anchor;
    let mut rotation = use_signal(|| None::<RotationAnalysis>);
    let mut loading = use_signal(|| false);

    // Context menu state for right-click "Set as range start/end"
    let mut context_menu_pos = use_signal(|| None::<(f64, f64)>);
    let mut context_menu_time = use_signal(|| 0.0f32);

    // Track source in a signal so effects can react to changes
    let mut tracked_source = use_signal(|| props.selected_source.clone());
    if *tracked_source.read() != props.selected_source {
        tracked_source.set(props.selected_source.clone());
    }

    // Track time_range so effects react to phase/time filter changes
    let mut tracked_time_range = use_signal(|| props.time_range);
    if *tracked_time_range.read() != props.time_range {
        tracked_time_range.set(props.time_range);
    }

    // Flag: user has clicked Create (reset on source/anchor change)
    // Initialize as active if we have a held anchor (re-mount with persisted state)
    let mut rotation_active = use_signal(|| selected_anchor.peek().is_some());

    // Track previous source to detect actual player changes vs. re-mounts
    let mut prev_source = use_signal(|| props.selected_source.clone());

    let enc_idx = props.encounter_idx;

    // Load available abilities when source changes, validate held anchor
    use_effect(move || {
        let source = tracked_source.read().clone();
        let prev = prev_source.peek().clone();
        let is_source_change = source != prev;

        if is_source_change {
            prev_source.set(source.clone());
            rotation.set(None);
            rotation_active.set(false);
        }

        let Some(source_name) = source else {
            available_abilities.set(Vec::new());
            selected_anchor.set(None);
            return;
        };

        spawn(async move {
            // Fetch with a dummy anchor to get the abilities list
            let result = api::query_rotation(enc_idx, &source_name, 0, None).await;
            if let Some(analysis) = result {
                // Validate held anchor exists in this player's abilities
                let held = *selected_anchor.peek();
                if let Some(anchor_id) = held {
                    if analysis.abilities.iter().any(|(id, _)| *id == anchor_id) {
                        // Anchor is valid — auto-activate if we had a persisted anchor
                        if !is_source_change {
                            rotation_active.set(true);
                        }
                    } else {
                        selected_anchor.set(None);
                    }
                }
                available_abilities.set(analysis.abilities);
            }
        });
    });

    // Query rotation when an anchor is picked (rotation_active) or time_range changes
    use_effect(move || {
        let tr = tracked_time_range();
        let active = rotation_active();

        if !active {
            return;
        }
        let Some(anchor_id) = selected_anchor() else {
            return;
        };
        let Some(ref source_name) = *tracked_source.peek() else {
            return;
        };
        let source_name = source_name.clone();

        let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
            None
        } else {
            Some(tr)
        };

        loading.set(true);
        spawn(async move {
            let result = api::query_rotation(enc_idx, &source_name, anchor_id, tr_opt.as_ref()).await;
            rotation.set(result);
            loading.set(false);
        });
    });

    let abilities: Vec<(i64, String)> = available_abilities
        .read()
        .iter()
        .map(|(id, name)| (*id, display_name(*id, name).into_owned()))
        .collect();
    let source = props.selected_source.clone();

    rsx! {
        div { class: "rotation-view",
            // Controls row
            div { class: "rotation-controls",
                label { title: "Each cast of this ability starts a new row", "Rotation cycle starts with:" }
                AnchorPicker {
                    abilities: abilities.clone(),
                    selected: selected_anchor(),
                    on_pick: move |anchor: i64| {
                        selected_anchor.set(Some(anchor));
                        rotation.set(None);
                        rotation_active.set(true);
                    },
                }
                AbilityNamingPills {}
            }

            if source.is_none() {
                div { class: "rotation-placeholder",
                    "Select a player from the sidebar to view their rotation."
                }
            } else if selected_anchor().is_none() {
                div { class: "rotation-placeholder",
                    "Pick the ability that starts each rotation cycle."
                }
            } else if rotation().is_none() && !loading() && rotation_active() {
                div { class: "rotation-placeholder",
                    "Couldn't build a rotation for this ability."
                }
            }

            // Rotation cycles
            if let Some(ref analysis) = rotation() {
                if analysis.cycles.is_empty() {
                    div { class: "rotation-placeholder",
                        "No rotation data found for the selected anchor ability."
                    }
                } else {
                    GcdSummaryLine { summary: analysis.summary.clone(), eu }
                    div { class: "rotation-cycles",
                        for (i, cycle) in analysis.cycles.iter().enumerate() {
                            div { class: "rotation-cycle",
                                key: "{i}",
                                // Per-cycle stats
                                div { class: "rotation-cycle-stats",
                                    span { class: "cycle-stat cycle-duration",
                                        "{formatting::format_decimal(cycle.duration_secs, 1, eu)}s"
                                    }
                                    if cycle.total_damage > 0.0 && cycle.duration_secs > 0.0 {
                                        span { class: "cycle-stat dps",
                                            span { class: "cycle-stat-label", "DPS " }
                                            "{format_number(cycle.total_damage / cycle.duration_secs as f64)}"
                                        }
                                    }
                                    if cycle.effective_heal > 0.0 && cycle.duration_secs > 0.0 {
                                        span { class: "cycle-stat hps",
                                            span { class: "cycle-stat-label", "EHPS " }
                                            "{format_number(cycle.effective_heal / cycle.duration_secs as f64)}"
                                        }
                                    }
                                    if cycle.hit_count > 0 {
                                        span { class: "cycle-stat crit",
                                            span { class: "cycle-stat-label", "Crit " }
                                            "{format_pct(cycle.crit_count, cycle.hit_count)}"
                                        }
                                    }
                                    if let Some((avg_gcd, downtime)) = cycle_gcd(cycle) {
                                        span { class: "cycle-stat",
                                            title: "Mean time between on-GCD presses in this block, downtime left out",
                                            span { class: "cycle-stat-label", "Avg GCD " }
                                            "{formatting::format_decimal(avg_gcd, 3, eu)}s"
                                        }
                                        if downtime > 0.0 {
                                            span { class: "cycle-stat",
                                                title: "Gap time while the rest of the raid dealt no damage for 7s or more, or you were dead",
                                                span { class: "cycle-stat-label", "Downtime " }
                                                "{formatting::format_decimal(downtime, 3, eu)}s"
                                            }
                                        }
                                    }
                                }
                                div { class: "rotation-slots",
                                    for (j, slot) in cycle.slots.iter().enumerate() {
                                        {
                                        let gcd_time = slot.gcd_ability.time_secs;
                                        let gcd_name = display_name(slot.gcd_ability.ability_id, &slot.gcd_ability.ability_name).into_owned();
                                        rsx! {
                                        div { class: "gcd-slot", key: "{j}",
                                            // Off-GCD weaves stacked above, in press order: the last one nearest the GCD
                                            for (k, weave) in slot.off_gcd.iter().enumerate() {
                                                {
                                                let weave_time = weave.time_secs;
                                                let weave_name = display_name(weave.ability_id, &weave.ability_name).into_owned();
                                                rsx! {
                                                div { key: "w{k}",
                                                    class: if weave_time < 0.0 { "weave precast" } else { "weave" },
                                                    title: "{weave_title(&weave_name, weave_time, gcd_time, eu)}",
                                                    oncontextmenu: move |e: MouseEvent| {
                                                        if props.on_range_change.is_some() {
                                                            e.prevent_default();
                                                            context_menu_pos.set(Some((e.client_coordinates().x, e.client_coordinates().y)));
                                                            context_menu_time.set(weave_time);
                                                        }
                                                    },
                                                    AbilityIcon {
                                                        ability_id: display_id(weave.ability_id),
                                                        size: 28,
                                                        fallback: weave_name.clone(),
                                                    }
                                                    // Time from this press to the next GCD
                                                    if gcd_time >= weave_time {
                                                        span { class: "weave-to-gcd", "{formatting::format_decimal(gcd_time - weave_time, 1, eu)}" }
                                                    }
                                                }
                                                }
                                                }
                                            }
                                            // GCD ability on bottom
                                            div {
                                                class: "{gcd_main_class(gcd_time, slot.channel.as_ref())}",
                                                title: "{slot_title(&gcd_name, gcd_time, slot.channel.as_ref(), eu)}",
                                                oncontextmenu: move |e: MouseEvent| {
                                                    if props.on_range_change.is_some() {
                                                        e.prevent_default();
                                                        context_menu_pos.set(Some((e.client_coordinates().x, e.client_coordinates().y)));
                                                        context_menu_time.set(gcd_time);
                                                    }
                                                },
                                                AbilityIcon {
                                                    ability_id: display_id(slot.gcd_ability.ability_id),
                                                    size: 40,
                                                    fallback: gcd_name.clone(),
                                                }
                                                // Cut channel: ticks landed of a full channel
                                                if let Some(c) = slot.channel.filter(|c| c.is_cut()) {
                                                    span { class: "gcd-channel-ticks", "{c.ticks}/{c.full_ticks}" }
                                                }
                                            }
                                            // GCD gap timing
                                            match slot.gcd_gap {
                                                Some(gap) => rsx! { span { class: "gcd-gap-time", "{formatting::format_decimal(gap, 3, eu)}" } },
                                                None => rsx! { span { class: "gcd-gap-time", visibility: "hidden", "0.000" } },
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

            // Context menu for "Set as range start/end"
            if let Some((x, y)) = *context_menu_pos.read() {
                if props.on_range_change.is_some() {
                    div {
                        class: "context-menu-backdrop",
                        onclick: move |_| context_menu_pos.set(None),
                    }
                    div {
                        class: "log-context-menu",
                        // Kept inside the window when opened near its right or bottom edge
                        style: "position: fixed; left: min({x}px, calc(100vw - 17em)); top: min({y}px, calc(100vh - 13em)); z-index: 1000;",
                        div {
                            class: "context-menu-item",
                            onclick: move |_| {
                                let t = *context_menu_time.read();
                                if let Some(ref handler) = props.on_range_change {
                                    handler.call(TimeRange::new(t.max(0.0), props.time_range.end));
                                }
                                context_menu_pos.set(None);
                            },
                            "Set as range start"
                        }
                        div {
                            class: "context-menu-item",
                            onclick: move |_| {
                                let t = *context_menu_time.read();
                                if let Some(ref handler) = props.on_range_change {
                                    handler.call(TimeRange::new(props.time_range.start, t));
                                }
                                context_menu_pos.set(None);
                            },
                            "Set as range end"
                        }
                    }
                }
            }
        }
    }
}

/// Ability tooltip; a precast also says how long before the pull it was
/// pressed, a cut channel how many of its ticks landed
fn slot_title(name: &str, time_secs: f32, channel: Option<&ChannelPress>, eu: bool) -> String {
    let mut title = name.to_string();
    if time_secs < 0.0 {
        title += &format!(
            " (precast, {}s before pull)",
            formatting::format_decimal(-time_secs, 1, eu)
        );
    }
    if let Some(c) = channel
        && c.is_cut()
    {
        let how = if c.outcome == ChannelOutcome::Interrupted {
            "interrupted"
        } else {
            "clipped"
        };
        title += &format!(": {how}, {} of {} ticks", c.ticks, c.full_ticks);
    }
    title
}

/// A block's mean gap between on-GCD presses with downtime left out, and its
/// downtime; each in-combat gap counts in the block of the press it leads into
fn cycle_gcd(cycle: &RotationCycle) -> Option<(f32, f32)> {
    let (mut gaps, mut downtime, mut n) = (0.0, 0.0, 0u32);
    for slot in &cycle.slots {
        // In-combat gaps only, like the summary: not from a precast
        if let Some(gap) = slot.gcd_gap
            && slot.gcd_ability.time_secs - gap >= 0.0
        {
            gaps += gap;
            downtime += slot.gap_downtime_secs;
            n += 1;
        }
    }
    (n > 0).then(|| ((gaps - downtime) / n as f32, downtime))
}

/// Off-GCD tooltip: the ability title plus the time until the next GCD
fn weave_title(name: &str, time_secs: f32, gcd_time: f32, eu: bool) -> String {
    let title = slot_title(name, time_secs, None, eu);
    if gcd_time >= time_secs {
        format!(
            "{title}: {}s before the next GCD",
            formatting::format_decimal(gcd_time - time_secs, 2, eu)
        )
    } else {
        title
    }
}

/// Classes for the GCD icon: precast, clipped or interrupted channel
fn gcd_main_class(time_secs: f32, channel: Option<&ChannelPress>) -> String {
    let mut class = String::from("gcd-main");
    if time_secs < 0.0 {
        class += " precast";
    }
    match channel.map(|c| c.outcome) {
        Some(ChannelOutcome::Clipped) => class += " clipped",
        Some(ChannelOutcome::Interrupted) => class += " interrupted",
        _ => {}
    }
    class
}

/// One line of GCD numbers for the player and range shown
#[component]
fn GcdSummaryLine(summary: GcdSummary, eu: bool) -> Element {
    let secs = |v: f32, places: usize| format!("{}s", formatting::format_decimal(v, places, eu));
    let channels = format!(
        "{} / {} / {}",
        summary.channels_full, summary.channels_clipped, summary.channels_interrupted
    );
    rsx! {
        div { class: "gcd-summary",
            SummaryBox { label: "GCDs", value: summary.gcd_count.to_string() }
            SummaryBox {
                label: "Expected GCD",
                value: secs(summary.expected_gcd_secs, 3),
                hint: "Your GCD as measured: where gaps between instant on-GCD presses pile up (pressing on time), not their average",
            }
            SummaryBox { label: "Median gap", value: secs(summary.median_gap_secs, 3) }
            SummaryBox {
                label: "Long gaps",
                value: summary.long_gaps.to_string(),
                sub: format!("{} lost", secs(summary.lost_secs, 3)),
                hint: "Gaps longer than the ability pressed takes (GCD, cast or full channel) while the raid kept fighting, and the time past it",
            }
            SummaryBox {
                label: "Downtime",
                value: secs(summary.downtime_secs, 3),
                hint: "Gap time while the rest of the raid dealt no damage for 7s or more, or you were dead",
            }
            SummaryBox { label: "Channels", value: channels, sub: "full / clipped / interrupted" }
        }
    }
}

/// One labelled number in the GCD summary
#[component]
fn SummaryBox(
    label: &'static str,
    value: String,
    #[props(default, into)] sub: String,
    #[props(default)] hint: &'static str,
) -> Element {
    rsx! {
        div { class: "gcd-summary-box", title: hint,
            span { class: "gcd-summary-label", "{label}" }
            span { class: "gcd-summary-value", "{value}" }
            // Always present so every box's value sits on the same line
            span { class: "gcd-summary-sub", "{sub}" }
        }
    }
}

/// The cycle-start ability: a select-looking button over a list with each
/// ability's icon (a native select cannot show images). Picks are logged
/// ids; icons follow the mirror naming preference like the names do
#[component]
fn AnchorPicker(abilities: Vec<(i64, String)>, selected: Option<i64>, on_pick: EventHandler<i64>) -> Element {
    let mut open = use_signal(|| false);
    let current = selected.and_then(|id| abilities.iter().find(|(a, _)| *a == id).cloned());
    rsx! {
        div { class: "nav-menu rotation-anchor",
            button {
                class: "select-trigger rotation-anchor-select",
                onclick: move |_| open.toggle(),
                match current {
                    Some((id, name)) => rsx! {
                        AbilityIcon { ability_id: display_id(id), size: 18 }
                        span { class: "rotation-anchor-name", "{name}" }
                    },
                    None => rsx! { "-- Select Ability --" },
                }
            }
            if open() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                div { class: "nav-menu-list rotation-anchor-list",
                    for (id, name) in abilities {
                        button {
                            key: "{id}",
                            class: if Some(id) == selected { "nav-menu-item active" } else { "nav-menu-item" },
                            onclick: move |_| {
                                open.set(false);
                                on_pick.call(id);
                            },
                            AbilityIcon { ability_id: display_id(id), size: 20 }
                            "{name}"
                        }
                    }
                }
            }
        }
    }
}
