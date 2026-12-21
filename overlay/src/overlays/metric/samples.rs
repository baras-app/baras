//! Sample rows a metric overlay draws in move mode when it has nothing live.

use std::sync::Arc;

use baras_core::PlayerMetrics;

use super::MetricEntry;
use crate::overlays::samples::SAMPLE_PLAYERS;

const TOP_RATE: f32 = 1_850_000.0;
const FIGHT_SECS: i64 = 90;

fn sample_stats(name: &str, rate: i64, share: f32) -> PlayerMetrics {
    // (rate, total) of a stat that runs at `fraction` of the top rate
    let stat = |fraction: f32| {
        let rate = (TOP_RATE * fraction * share) as i64;
        (rate, rate * FIGHT_SECS)
    };
    let (edps, total_damage_effective) = stat(0.85);
    let (bossdps, total_damage_boss) = stat(0.9);
    let (hps, total_healing) = stat(0.5);
    let (ehps, total_healing_effective) = stat(0.4);
    let (tps, total_threat) = stat(0.6);
    let (dtps, total_damage_taken) = stat(0.3);
    let (edtps, total_damage_taken_effective) = stat(0.2);
    let (abs, total_shielding) = stat(0.1);
    let (htps, total_healing_received) = stat(0.25);
    let (ehtps, total_healing_received_effective) = stat(0.2);
    let (_, total_shield_absorbed) = stat(0.08);
    PlayerMetrics {
        name: name.to_string(),
        dps: rate,
        edps,
        bossdps,
        total_damage: rate * FIGHT_SECS,
        total_damage_effective,
        total_damage_boss,
        damage_crit_pct: 28.0 + 10.0 * share,
        crit_damage_pct: 40.0 + 10.0 * share,
        hps,
        ehps,
        total_healing,
        total_healing_effective,
        heal_crit_pct: 24.0 + 10.0 * share,
        effective_heal_pct: 78.0 + 10.0 * share,
        tps,
        total_threat,
        dtps,
        edtps,
        total_damage_taken,
        total_damage_taken_effective,
        abs,
        total_shielding,
        htps,
        ehtps,
        total_healing_received,
        total_healing_received_effective,
        defense_pct: 12.0 + 20.0 * share,
        shield_pct: 8.0 + 20.0 * share,
        total_shield_absorbed,
        apm: 38.0 + 24.0 * share,
        interrupt_casts: (1.0 + 5.0 * share) as u32,
        ..Default::default()
    }
}

/// `n` descending rows from the sample roster, repeating it with a numeric suffix
pub(super) fn sample_metrics(n: usize, numbered: bool) -> Vec<MetricEntry> {
    let roster = SAMPLE_PLAYERS.len();
    (0..n)
        .map(|i| {
            let (base, share, class, discipline, role) = SAMPLE_PLAYERS[i % roster];
            let round = i / roster;
            // Without Show Rank the row count tells players how many rows the window holds
            let name = if numbered {
                if round == 0 {
                    base.to_string()
                } else {
                    format!("{base} {}", round + 1)
                }
            } else {
                format!("{base} ({})", i + 1)
            };
            // Later rounds stay below the previous one so the order holds
            let share = share * 0.35_f32.powi(round as i32);
            let rate = (TOP_RATE * share) as i64;
            let mut class_name = class.to_string();
            class_name[..1].make_ascii_uppercase();

            let mut entry = MetricEntry::new(&name, rate, TOP_RATE as i64)
                .with_total(rate * FIGHT_SECS)
                .with_class_icon(class.to_string(), role)
                .with_discipline_icon(discipline.to_string())
                .with_class_name(class_name);
            entry.player = Some(Arc::new(sample_stats(&name, rate, share)));
            entry
        })
        .collect()
}
