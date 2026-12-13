//! What the Compare pop-up counts: one switch, in the tables' titles, drives
//! the tables, the pairing of players and the Over Time charts.

use dioxus::prelude::*;

use baras_types::{CompareLines, RaidOverviewRow, TimeSeriesPoint};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Metric {
    Damage,
    BossDamage,
    Healing,
    HealingTaken,
    Taken,
    Threat,
    Apm,
}

impl Metric {
    pub(super) const ALL: [Self; 7] = [
        Self::Damage,
        Self::BossDamage,
        Self::Healing,
        Self::HealingTaken,
        Self::Taken,
        Self::Threat,
        Self::Apm,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::BossDamage => "Boss Damage",
            Self::Healing => "Healing",
            Self::HealingTaken => "Healing Taken",
            Self::Taken => "Damage Taken",
            Self::Threat => "Threat",
            Self::Apm => "Actions",
        }
    }

    /// Short unit of the metric
    pub(super) fn unit(self) -> &'static str {
        match self {
            Self::Damage => "DPS",
            Self::BossDamage => "Boss DPS",
            Self::Healing => "EHPS",
            Self::HealingTaken => "EHTPS",
            Self::Taken => "DTPS",
            Self::Threat => "TPS",
            Self::Apm => "APM",
        }
    }

    /// What the tables count, spelled out
    pub(super) fn spelled(self) -> &'static str {
        match self {
            Self::Damage => "Damage per Second",
            Self::BossDamage => "Boss Damage per Second",
            Self::Healing => "Effective Healing per Second",
            Self::HealingTaken => "Effective Healing Taken per Second",
            Self::Taken => "Damage Taken per Second",
            Self::Threat => "Threat per Second",
            Self::Apm => "Actions per Minute",
        }
    }

    pub(super) fn of(self, r: &RaidOverviewRow) -> f64 {
        match self {
            Self::Damage => r.dps,
            Self::BossDamage => r.boss_dps,
            Self::Healing => r.ehps,
            Self::HealingTaken => r.ehtps,
            Self::Taken => r.dtps,
            Self::Threat => r.tps,
            Self::Apm => r.apm,
        }
    }

    /// What it counts, for the picker's tooltip
    pub(super) fn about(self) -> &'static str {
        match self {
            Self::Damage => "DPS: damage done to every target, per second",
            Self::BossDamage => "Boss DPS: damage done to the bosses only, per second",
            Self::Healing => "EHPS: healing that landed, overhealing left out, per second",
            Self::HealingTaken => "EHTPS: effective healing each player received, per second",
            Self::Taken => "DTPS: damage each player took, per second",
            Self::Threat => "TPS: threat generated, per second",
            Self::Apm => "APM: abilities pressed per minute",
        }
    }

    /// Running totals for the Over Time charts; none for actions
    pub(super) fn line(self, l: &CompareLines) -> Option<&[TimeSeriesPoint]> {
        Some(match self {
            Self::Damage => &l.damage,
            Self::BossDamage => &l.boss_damage,
            Self::Healing => &l.healing,
            Self::HealingTaken => &l.healing_taken,
            Self::Taken => &l.taken,
            Self::Threat => &l.threat,
            Self::Apm => return None,
        })
    }

    /// (crit rate, share dealt by crits) of a player, where crits are the
    /// player's own: damage and healing done
    pub(super) fn crits(self, r: &RaidOverviewRow) -> Option<(f64, f64)> {
        match self {
            Self::Damage => Some((r.damage_crit_pct, r.crit_damage_pct)),
            Self::Healing => Some((r.healing_crit_pct, r.healing_crit_damage_pct)),
            _ => None,
        }
    }

    /// Whether less is the better side; None when neither side is better
    /// (healing received follows damage taken, threat depends on the role)
    pub(super) fn lower_is_better(self) -> Option<bool> {
        match self {
            Self::Taken => Some(true),
            Self::HealingTaken | Self::Threat => None,
            _ => Some(false),
        }
    }
}

/// A table's title with the metric to pick in it: "Abilities by [Damage per Second]"
#[component]
pub(super) fn MetricTitle(prefix: &'static str, metric: Signal<Metric>) -> Element {
    rsx! {
        div { class: "compare-section compare-title-ctl",
            label { r#for: "compare-metric", "{prefix}" }
            select {
                class: "select",
                id: "compare-metric",
                title: metric().about(),
                onchange: move |e| {
                    if let Some(m) = Metric::ALL.into_iter().find(|m| m.spelled() == e.value()) {
                        metric.set(m);
                    }
                },
                for m in Metric::ALL {
                    option { key: "{m.label()}", value: m.spelled(), selected: metric() == m, "{m.spelled()}" }
                }
            }
        }
    }
}
