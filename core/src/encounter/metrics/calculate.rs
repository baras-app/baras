use chrono::NaiveDateTime;

use crate::encounter::CombatEncounter;
use crate::encounter::roster::PlayerInfo;
use crate::game_data::Discipline;

use super::EntityMetrics;

/// Calculate per-entity DPS/HPS/etc. metrics.
///
/// `current_time` is used as the duration fallback while combat is still active.
/// Pass `interpolated_game_time()` from the live service path so the DPS/HPS
/// denominator stays in sync with the overlay display timer (both game-clock
/// anchored).  Pass `None` at finalization — `effective_end_time()` is already
/// set by then and provides the correct frozen end timestamp.
pub fn calculate_entity_metrics(
    enc: &CombatEncounter,
    player_disciplines: &hashbrown::HashMap<i64, PlayerInfo>,
    current_time: Option<NaiveDateTime>,
) -> Option<Vec<EntityMetrics>> {
    use EntityMetrics;

    let duration_ms = enc.lifecycle.duration_ms(current_time)?;
    if duration_ms <= 0 {
        return None;
    }

    let mut stats: Vec<EntityMetrics> = enc
        .metrics
        .accumulated_data
        .iter()
        .filter_map(|(id, acc)| {
            let name = enc.roster.get_entity_name(*id)?;
            let entity_type = enc.roster.get_entity_type(*id)?;

            // Landed hits only. Parsely counts misses/dodges as hits (crits / attempts),
            // so its crit % is lower for off-hand classes, whose off-hand stays under 100% accuracy.
            let damage_crit_pct = if acc.damage_hit_count > 0 {
                (acc.damage_crit_count as f32 / acc.damage_hit_count as f32) * 100.0
            } else {
                0.0
            };
            let heal_crit_pct = if acc.heal_count > 0 {
                (acc.heal_crit_count as f32 / acc.heal_count as f32) * 100.0
            } else {
                0.0
            };
            let effective_heal_pct = if acc.healing_done > 0 {
                (acc.healing_effective as f32 / acc.healing_done as f32) * 100.0
            } else {
                0.0
            };
            let defense_pct = if acc.attacks_received > 0 {
                (acc.defense_count as f32 / acc.attacks_received as f32) * 100.0
            } else {
                0.0
            };
            let shield_pct = if acc.hits_received > 0 {
                (acc.shield_roll_count as f32 / acc.hits_received as f32) * 100.0
            } else {
                0.0
            };

            // Look up discipline info from session-level registry (source of truth)
            let (discipline, discipline_name, class_name) = if let Some(player) = player_disciplines.get(id) {
                let disc = Discipline::from_guid(player.discipline_id);
                let disc_name = if player.discipline_name.is_empty() {
                    None
                } else {
                    Some(player.discipline_name.clone())
                };
                // Derive class_name from Discipline enum (English) for CSS matching
                let cls_name = disc.map(|d| format!("{:?}", d.class()));
                (disc, disc_name, cls_name)
            } else {
                (None, None, None)
            };

            Some(EntityMetrics {
                entity_id: *id,
                entity_type,
                name,
                discipline,
                discipline_name,
                class_name,
                // This pull's own values; the registry covers a player whose batch came before the pull
                gear: enc
                    .roster
                    .gear
                    .get(id)
                    .copied()
                    .or_else(|| player_disciplines.get(id).map(|p| p.gear))
                    .unwrap_or_default(),
                total_damage: acc.damage_dealt,
                total_damage_boss: acc.damge_dealt_boss,
                total_damage_effective: acc.damage_dealt_effective,
                dps: (acc.damage_dealt * 1000 / duration_ms) as i32,
                edps: (acc.damage_dealt_effective * 1000 / duration_ms) as i32,
                bossdps: (acc.damge_dealt_boss * 1000 / duration_ms) as i32,
                damage_crit_pct,
                crit_damage_pct: if acc.damage_dealt > 0 {
                    (acc.damage_crit_total as f64 / acc.damage_dealt as f64 * 100.0) as f32
                } else {
                    0.0
                },
                total_healing: acc.healing_done + acc.shielding_given,
                total_healing_effective: acc.healing_effective + acc.shielding_given,
                hps: ((acc.healing_done + acc.shielding_given) * 1000 / duration_ms) as i32,
                ehps: ((acc.healing_effective + acc.shielding_given) * 1000 / duration_ms) as i32,
                heal_crit_pct,
                effective_heal_pct,
                abs: (acc.shielding_given * 1000 / duration_ms) as i32,
                total_shielding: acc.shielding_given,
                total_damage_taken: acc.damage_received,
                total_damage_taken_effective: acc.damage_received_effective,
                dtps: (acc.damage_received * 1000 / duration_ms) as i32,
                edtps: (acc.damage_received_effective * 1000 / duration_ms) as i32,
                htps: (acc.healing_received * 1000 / duration_ms) as i32,
                ehtps: (acc.healing_received_effective * 1000 / duration_ms) as i32,
                total_healing_received: acc.healing_received,
                total_healing_received_effective: acc.healing_received_effective,
                defense_pct,
                shield_pct,
                total_shield_absorbed: acc.shield_roll_absorbed,
                taunt_count: acc.taunt_count,
                apm: (acc.actions as f32 * 60000.0 / duration_ms as f32),
                interrupt_casts: acc.interrupt_casts,
                tps: (acc.threat_generated * 1000.0 / duration_ms as f64) as i32,
                total_threat: acc.threat_generated as i64,
            })
        })
        .collect();

    stats.sort_by_key(|x| std::cmp::Reverse(x.dps));
    Some(stats)
}
