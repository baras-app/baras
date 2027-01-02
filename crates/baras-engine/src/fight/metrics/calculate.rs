use crate::game_time::GameTime;

use crate::fight::Fight;
use crate::fight::roster::PlayerInfo;
use crate::game_data::Discipline;
use crate::log::EntityKind;

use super::{EntityMetrics, PlayerMetrics};

pub const COMPANION_ICON: &str = "companion.png";

/// `now` is game time, the end of the fight while it is in progress: live, pass the time the overlay timer shows.
pub(crate) fn calculate_entity_metrics(
    enc: &Fight,
    player_disciplines: &hashbrown::HashMap<i64, PlayerInfo>,
    local_player_id: i64,
    now: GameTime,
) -> Option<Vec<EntityMetrics>> {
    let is_pvp = enc.is_pvp();

    let duration_ms = enc.lifecycle.duration_ms(now)?;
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

            // Landed hits only. Parsely counts misses/dodges as hits (crits / attempts), so its crit % is lower for
            // off-hand classes, whose off-hand stays under 100% accuracy.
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

            let (discipline, discipline_name, class_name) = if let Some(player) = player_disciplines.get(id) {
                let disc = Discipline::from_guid(player.discipline_id);
                let disc_name = if player.discipline_name.is_empty() {
                    None
                } else {
                    Some(player.discipline_name.clone())
                };
                // English enum name, for CSS matching
                let cls_name = disc.map(|d| format!("{:?}", d.class()));
                (disc, disc_name, cls_name)
            } else {
                (None, None, None)
            };

            // This pull's own values; the registry covers a player whose batch came before the pull
            let gear = enc
                .roster
                .gear
                .get(id)
                .copied()
                .or_else(|| player_disciplines.get(id).map(|p| p.gear))
                .unwrap_or_default();
            let per_second = |total: i64| total * 1000 / duration_ms;
            let healing = acc.healing_done + acc.shielding_given;
            let healing_effective = acc.healing_effective + acc.shielding_given;

            Some(EntityMetrics {
                kind: entity_type,
                numbers: PlayerMetrics {
                    entity_id: *id,
                    name: name.to_string(),
                    discipline,
                    discipline_name,
                    class_name,
                    class_icon: discipline
                        .map(|d| d.icon_name())
                        .or((entity_type == EntityKind::Companion).then_some(COMPANION_ICON))
                        .map(str::to_string),
                    role_icon: discipline.map(|d| d.role().icon_name().to_string()),
                    item_rating: gear.item_rating,
                    durability: gear.durability,
                    dps: per_second(acc.damage_dealt),
                    edps: per_second(acc.damage_dealt_effective),
                    bossdps: per_second(acc.damage_dealt_boss),
                    total_damage: acc.damage_dealt,
                    total_damage_effective: acc.damage_dealt_effective,
                    total_damage_boss: acc.damage_dealt_boss,
                    damage_crit_pct,
                    crit_damage_pct: if acc.damage_dealt > 0 {
                        (acc.damage_crit_total as f64 / acc.damage_dealt as f64 * 100.0) as f32
                    } else {
                        0.0
                    },
                    hps: per_second(healing),
                    ehps: per_second(healing_effective),
                    total_healing: healing,
                    total_healing_effective: healing_effective,
                    heal_crit_pct,
                    effective_heal_pct,
                    tps: (acc.threat_generated * 1000.0 / duration_ms as f64) as i64,
                    total_threat: acc.threat_generated as i64,
                    dtps: per_second(acc.damage_received),
                    edtps: per_second(acc.damage_received_effective),
                    total_damage_taken: acc.damage_received,
                    total_damage_taken_effective: acc.damage_received_effective,
                    abs: per_second(acc.shielding_given),
                    total_shielding: acc.shielding_given,
                    htps: per_second(acc.healing_received),
                    ehtps: per_second(acc.healing_received_effective),
                    total_healing_received: acc.healing_received,
                    total_healing_received_effective: acc.healing_received_effective,
                    defense_pct,
                    shield_pct,
                    total_shield_absorbed: acc.shield_roll_absorbed,
                    apm: (acc.actions as f32 * 60000.0 / duration_ms as f32),
                    interrupt_casts: acc.interrupt_casts,
                    pvp_faction: is_pvp
                        .then(|| enc.pvp.factions.faction_of(*id, local_player_id))
                        .flatten(),
                },
                taunt_count: acc.taunt_count,
                actions: acc.actions,
                hits: acc.damage_hit_count,
                crit_hits: acc.damage_crit_count,
                heals: acc.heal_count,
                crit_heals: acc.heal_crit_count,
                total_damage_absorbed: acc.damage_absorbed,
                attacks_received: acc.attacks_received,
                hits_received: acc.hits_received,
                attacks_defended: acc.defense_count,
                hits_shielded: acc.shield_roll_count,
            })
        })
        .collect();

    stats.sort_by_key(|x| (std::cmp::Reverse(x.numbers.dps), x.numbers.entity_id));
    Some(stats)
}
