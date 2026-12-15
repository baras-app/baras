//! One challenge's card in the Overview tab. Per-occurrence challenges get
//! a Total card and an Individual card whose buttons step through the windows.

use std::collections::HashMap;

use dioxus::prelude::*;

use super::copy_summary::CopyChallengeButton;

use crate::components::PlayerName;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::encounter_types::{ChallengePlayerSummary, ChallengeSummary};
use crate::components::overview_table::pct_tier;
use baras_types::{ChallengeRating, ChallengeRatings, formatting, percentile_label};

/// What one card shows: the total or a single window
struct View<'a> {
    title: String,
    total_value: i64,
    per_second: Option<f32>,
    duration_secs: f32,
    by_player: &'a [ChallengePlayerSummary],
    /// Parsely percentile by player name; None when the challenge isn't rated
    ratings: Option<&'a HashMap<String, ChallengeRating>>,
}

#[component]
pub(super) fn ChallengeCard(
    challenge: ChallengeSummary,
    /// Player name → (role icon, class icon, discipline name)
    player_icons: HashMap<String, (Option<String>, Option<String>, String)>,
    eu: bool,
    /// Encounter and the challenge's position on it, for sharing the card
    share: Option<(u32, usize)>,
    /// Parsely percentiles of this challenge, when it is rated
    ratings: Option<ChallengeRatings>,
) -> Element {
    let copy = |occurrence: Option<usize>| match share {
        Some((encounter_idx, index)) => rsx! {
            CopyChallengeButton { encounter_idx, index, occurrence }
        },
        None => rsx! {},
    };
    // Index of the window the Individual card shows
    let mut view = use_signal(|| 0usize);
    let count = challenge.occurrences.len();
    // Closing tooltip line of every badge: how old the Parsely data is
    let note = ratings.as_ref().map(|r| r.source.updated_note()).unwrap_or_default();
    let total = |title: String| View {
        title,
        total_value: challenge.total_value,
        per_second: challenge.per_second,
        duration_secs: challenge.duration_secs,
        by_player: &challenge.by_player,
        ratings: ratings.as_ref().map(|r| &r.total).filter(|r| !r.is_empty()),
    };
    if count == 0 {
        return card(
            &challenge,
            total(challenge.name.clone()),
            &player_icons,
            eu,
            copy(None),
            &note,
        );
    }

    let i = view().min(count - 1);
    let o = &challenge.occurrences[i];
    let single = View {
        title: format!("{} (Individual)", challenge.name),
        total_value: o.total_value,
        per_second: o.per_second,
        duration_secs: o.duration_secs,
        by_player: &o.by_player,
        ratings: ratings
            .as_ref()
            .and_then(|r| r.windows.get(i))
            .filter(|r| !r.is_empty()),
    };
    let nav = rsx! {
        span { class: "challenge-occ-nav",
            button {
                class: "btn btn-xs",
                title: "Previous occurrence",
                onclick: move |_| view.set((i + count - 1) % count),
                i { class: "fa-solid fa-chevron-left" }
            }
            span { class: "challenge-occ-count", "#{i + 1} of {count}" }
            button {
                class: "btn btn-xs",
                title: "Next occurrence",
                onclick: move |_| view.set((i + 1) % count),
                i { class: "fa-solid fa-chevron-right" }
            }
            {copy(Some(i))}
        }
    };
    rsx! {
        div { class: "challenge-card-pair",
            {card(&challenge, total(format!("{} (Total)", challenge.name)), &player_icons, eu, copy(None), &note)}
            {card(&challenge, single, &player_icons, eu, nav, &note)}
        }
    }
}

fn card(
    challenge: &ChallengeSummary,
    v: View,
    player_icons: &HashMap<String, (Option<String>, Option<String>, String)>,
    eu: bool,
    nav: Element,
    note: &str,
) -> Element {
    let View {
        title,
        total_value,
        per_second,
        duration_secs,
        by_player,
        ratings,
    } = v;
    let format_compact = |n: i64| formatting::format_compact(n, eu);
    let duration_str = formatting::format_duration(duration_secs as i64);
    let per_sec_str = per_second.map(|ps| format_compact(ps as i64)).unwrap_or_default();
    let columns = challenge.columns.as_str();
    let show_total = matches!(columns, "TotalPercent" | "TotalPerSecond" | "TotalOnly");
    let show_ps = matches!(columns, "PerSecondPercent" | "TotalPerSecond" | "PerSecondOnly");
    let show_pct = matches!(columns, "TotalPercent" | "PerSecondPercent" | "PercentOnly");
    let bar_color = challenge
        .color
        .map(|c| format!("rgba({}, {}, {}, 0.15)", c[0], c[1], c[2]))
        .unwrap_or_else(|| "rgba(74, 144, 217, 0.15)".to_string());
    // Bars scale to the top player so the leader spans the full row
    let max_pct = by_player.iter().map(|p| p.percent).fold(0.0, f32::max);

    rsx! {
        div { class: "challenge-card",
            div { class: "challenge-card-header",
                span { class: "challenge-name", "{title}" }
                {nav}
                span { class: "challenge-total",
                    "{format_compact(total_value)}"
                    if !per_sec_str.is_empty() {
                        span { class: "text-muted", " ({per_sec_str}/s)" }
                    }
                }
                span { class: "challenge-duration text-muted", "{duration_str}" }
            }
            if !by_player.is_empty() {
                div { class: "challenge-players",
                    div { class: "challenge-player-header",
                        span { class: "challenge-player-name", "Player" }
                        if show_ps {
                            span { class: "challenge-player-ps", "/s" }
                        }
                        if show_total {
                            span { class: "challenge-player-value", "Total" }
                        }
                        if show_pct {
                            span { class: "challenge-player-pct", "%" }
                        }
                        if ratings.is_some() {
                            span { class: "challenge-rating-slot" }
                        }
                    }
                    for player in by_player.iter() {
                        {
                            let bar_pct = if max_pct > 0.0 { player.percent / max_pct * 100.0 } else { 0.0 };
                            let ps_str = player.per_second.map(|ps| format_compact(ps as i64)).unwrap_or_default();
                            rsx! {
                                div { class: "challenge-player-row",
                                    div {
                                        class: "challenge-bar-fill",
                                        style: "width: {bar_pct:.1}%; background: {bar_color}",
                                    }
                                    span { class: "challenge-player-name",
                                        if let Some((role, class, discipline)) = player_icons.get(&player.name) {
                                            if let Some(asset) = role.as_deref().and_then(get_role_icon) {
                                                img { class: "role-icon", src: *asset, alt: "" }
                                            }
                                            if let Some(asset) = class.as_deref().and_then(get_class_icon) {
                                                img { class: "class-icon", src: *asset, title: "{discipline}", alt: "" }
                                            }
                                        }
                                        PlayerName { name: player.name.clone() }
                                    }
                                    if show_ps && !ps_str.is_empty() {
                                        span { class: "challenge-player-ps", "{ps_str}/s" }
                                    }
                                    if show_total {
                                        span { class: "challenge-player-value", "{format_compact(player.value)}" }
                                    }
                                    if show_pct {
                                        span { class: "challenge-player-pct", "{formatting::format_pct_f32(player.percent, eu)}" }
                                    }
                                    if let Some(ratings) = ratings {
                                        if let Some(r) = ratings.get(&player.name) {
                                            span {
                                                class: "challenge-rating-slot pct-badge {pct_tier(r.pct)}",
                                                title: "{percentile_label(r.pct)}\n{r.count} total {player_icons.get(&player.name).map_or(\"discipline\", |i| i.2.as_str())} parses (mirror included)\n{note}",
                                                "{r.pct}"
                                            }
                                        } else {
                                            span { class: "challenge-rating-slot" }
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
