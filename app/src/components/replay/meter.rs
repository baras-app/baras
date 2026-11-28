//! Boxes over the map listing each player's rate for a metric: over the whole
//! fight so far, or over its last seconds. A PvP match lists each team on its
//! own, with its own total.

use dioxus::prelude::*;

use baras_types::{PvpFaction, ReplayEntity, formatting};

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use super::loaded::RECENT_SECS;
use crate::components::class_icons::get_class_icon;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Metric {
    Dps,
    Hps,
    Dtps,
    Htps,
}

impl Metric {
    pub const ALL: [Self; 4] = [Self::Dps, Self::Hps, Self::Dtps, Self::Htps];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dps => "DPS",
            Self::Hps => "HPS",
            Self::Dtps => "DTPS",
            Self::Htps => "HTPS",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Dps => "Damage dealt per second",
            Self::Hps => "Effective healing done per second",
            Self::Dtps => "Damage taken per second",
            Self::Htps => "Effective healing received per second",
        }
    }

    /// The per-second series of an entity the metric is read from
    pub fn series(self, e: &ReplayEntity) -> &[u32] {
        match self {
            Self::Dps => &e.damage,
            Self::Hps => &e.healing,
            Self::Dtps => &e.damage_taken,
            Self::Htps => &e.healing_taken,
        }
    }

    fn float(self) -> (FloatBox, &'static str) {
        match self {
            Self::Dps => (FloatBox::MeterDps, "replay-meter dps"),
            Self::Hps => (FloatBox::MeterHps, "replay-meter hps"),
            Self::Dtps => (FloatBox::MeterDtps, "replay-meter dtps"),
            Self::Htps => (FloatBox::MeterHtps, "replay-meter htps"),
        }
    }
}

#[component]
pub(super) fn RaidMeter(metric: Metric) -> Element {
    let state = use_context::<ReplayState>();
    let entities = &state.loaded.data.entities;
    let recent = (state.recent)();
    let rows = state.loaded.meter((state.time)(), metric, recent);
    // Bars are a share of the best rate of either team
    let top = rows.first().map_or(1.0, |(_, rate)| rate.max(1.0));
    let (enemies, friends): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(index, _)| entities[*index].faction == Some(PvpFaction::Enemy));
    let compact = |v: f32| formatting::format_compact(v as i64, state.european);
    let (which, class) = metric.float();
    let title = if recent {
        format!("{} · last {RECENT_SECS}s", metric.label())
    } else {
        metric.label().to_string()
    };
    let teams = if enemies.is_empty() {
        vec![(title, "", friends)]
    } else {
        vec![
            (format!("{title} · Friends"), "team-friendly", friends),
            (format!("{title} · Enemies"), "team-enemy", enemies),
        ]
    };

    rsx! {
        Floating { which, class,
            for (title, team, rows) in teams {
                div { key: "{team}", class: "replay-meter-head", title: "{metric.hint()}",
                    span { "{title}" }
                    span { class: "replay-meter-value",
                        "{compact(rows.iter().map(|(_, rate)| rate).sum())}"
                    }
                }
                for (index, rate) in rows {
                    div { key: "{entities[index].id}", class: "replay-meter-row {team}",
                        div { class: "replay-meter-bar", style: "width: {rate * 100.0 / top:.1}%" }
                        if let Some(src) = entities[index].class_icon.as_deref().and_then(get_class_icon) {
                            img { class: "class-icon", src: *src, alt: "" }
                        }
                        span { class: "replay-meter-name", "{entities[index].name}" }
                        span { class: "replay-meter-value", "{compact(rate)}" }
                    }
                }
            }
        }
    }
}
