//! Every overlay as the app lists it: categories in order, with each toggle's icon and
//! tooltip. The Overlays page, the settings selector and the streaming list all read it.

use crate::types::{MetricType, OverlayType};

/// One overlay toggle
pub struct OverlayDef {
    pub kind: OverlayType,
    pub icon: &'static str,
    pub title: &'static str,
}

const fn overlay(kind: OverlayType, icon: &'static str, title: &'static str) -> OverlayDef {
    OverlayDef { kind, icon, title }
}

/// The hand-arranged categories; Metrics and PvP get the metric overlays in `categories`
#[rustfmt::skip]
const FIXED: [(&str, &[OverlayDef]); 4] = [
    ("General", &[
        overlay(OverlayType::Personal, "fa-solid fa-chart-bar", "Your own stats for the current fight"),
        overlay(OverlayType::Raid, "fa-solid fa-users", "Group health, HoTs, shields and debuffs"),
        overlay(OverlayType::Alerts, "fa-solid fa-bell", "Alert text from timers and effects"),
        overlay(OverlayType::CombatTime, "fa-solid fa-stopwatch", "Time in the current fight"),
        overlay(OverlayType::OperationTimer, "fa-solid fa-hourglass-half", "Clock for the whole operation run"),
        overlay(OverlayType::AbilityCast, "fa-solid fa-list-ol", "Your recent casts"),
    ]),
    ("Encounter", &[
        overlay(OverlayType::BossHealth, "fa-solid fa-heart-pulse", "Boss health bars with casts"),
        overlay(OverlayType::Challenges, "fa-solid fa-trophy", "Challenge cards for the current boss"),
        overlay(OverlayType::TimersA, "fa-solid fa-clock", "Boss timers, group A"),
        overlay(OverlayType::TimersB, "fa-solid fa-clock", "Boss timers, group B"),
        overlay(OverlayType::Notes, "fa-solid fa-note-sticky", "Boss notes written in the Encounter Builder"),
        overlay(OverlayType::BossPriority, "fa-solid fa-forward", "The boss's next major cast and its ability cooldowns"),
    ]),
    ("Effects", &[
        overlay(OverlayType::EffectsA, "fa-solid fa-bolt", "Tracked effects, group A"),
        overlay(OverlayType::EffectsB, "fa-solid fa-bolt", "Tracked effects, group B"),
        overlay(OverlayType::EffectsC, "fa-solid fa-bolt", "Tracked effects, group C"),
        overlay(OverlayType::Cooldowns, "fa-solid fa-rotate", "Ability cooldowns, group A"),
        overlay(OverlayType::CooldownsB, "fa-solid fa-rotate", "Ability cooldowns, group B"),
        overlay(OverlayType::DotTracker, "fa-solid fa-fire", "Your DoTs on each target"),
    ]),
    ("PvP", &[
        overlay(OverlayType::EnemyFrames, "fa-solid fa-heart-pulse", "Enemy team HP frames with disciplines and targets"),
        overlay(OverlayType::PvpScorecard, "fa-solid fa-medal", "Your own scoreboard stats for the current or last match"),
    ]),
];

/// Every overlay, by category in display order
pub fn categories() -> Vec<(&'static str, Vec<OverlayDef>)> {
    let metric = |m: &MetricType| overlay(OverlayType::Metric(*m), metric_icon(*m), metric_tooltip(*m));
    let pvp = MetricType::pvp();
    let mut out: Vec<_> = FIXED
        .iter()
        .map(|(name, defs)| {
            (
                *name,
                defs.iter()
                    .map(|d| overlay(d.kind, d.icon, d.title))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let metrics = MetricType::all()
        .iter()
        .filter(|m| !pvp.contains(m))
        .map(metric)
        .collect();
    // Metrics sit before PvP
    out.insert(out.len() - 1, ("Metrics", metrics));
    if let Some((_, defs)) = out.last_mut() {
        defs.extend(pvp.iter().map(metric));
    }
    out
}

/// What the bar measures and, for split bars, what each shade is
/// (`extract_values` in the backend's `overlay/metrics.rs`)
fn metric_tooltip(metric: MetricType) -> &'static str {
    match metric {
        MetricType::Dps => "All damage dealt",
        MetricType::EDps => "All damage dealt. Solid: damage to bosses. Lighter: damage to everything else",
        MetricType::BossDps => "Damage dealt to bosses only",
        MetricType::Hps => "All healing done. Solid: effective healing. Lighter: overheal",
        MetricType::EHps => "Effective healing done. Solid: healing. Blue: shielding",
        MetricType::Tps => "Threat generated",
        MetricType::Dtps => "Damage taken after mitigation",
        MetricType::Htps => "All healing received. Solid: effective healing. Lighter: overheal",
        MetricType::Apm => "Actions per minute",
        MetricType::Interrupts => "Interrupt casts",
        MetricType::IncomingDamage => {
            "DTPS by source over the past 20 seconds, with an optional total for the whole fight"
        }
    }
}

/// Font Awesome icon of an overlay toggle
fn metric_icon(metric: MetricType) -> &'static str {
    match metric {
        MetricType::Dps => "fa-solid fa-khanda",
        MetricType::EDps => "fa-solid fa-crosshairs",
        MetricType::BossDps => "fa-solid fa-skull",
        MetricType::Hps => "fa-solid fa-heart",
        MetricType::EHps => "fa-solid fa-hand-holding-heart",
        MetricType::Htps => "fa-solid fa-kit-medical",
        MetricType::Dtps => "fa-solid fa-shield",
        MetricType::Tps => "fa-solid fa-triangle-exclamation",
        MetricType::Apm => "fa-solid fa-gauge-high",
        MetricType::Interrupts => "fa-solid fa-hand",
        MetricType::IncomingDamage => "fa-solid fa-burst",
    }
}
