use crate::combat_log::CombatEvent;
use crate::encounter::CombatEncounter;
use crate::game_data::{defense_type, effect_id};

pub fn accumulate_data(enc: &mut CombatEncounter, event: &CombatEvent, local_player_id: i64) {
    // Only accumulate metrics once combat has started. Pre-combat events
    // (before EnterCombat sets enter_combat_time) are intentionally dropped
    // so that healing, threat, taunts, etc. don't inflate encounter totals.
    if enc.enter_combat_time.is_none() {
        return;
    }

    use crate::is_boss;

    let defense_type = event.details.defense_type_id;
    // Dummy parses end on the local player's last damage, even after ExitCombat
    // (Parsely's window). Grace activations before that damage count as actions.
    let after_exit = enc.exit_combat_time.is_some_and(|t| event.timestamp > t);
    if after_exit
        && event.source_entity.log_id == local_player_id
        && event.details.dmg_amount > 0
        && event.source_entity.log_id != event.target_entity.log_id
        && is_training_dummy_fight(enc)
    {
        enc.grace_damage_end = Some(event.timestamp);
        for source_id in std::mem::take(&mut enc.metrics.grace_actions) {
            enc.metrics.accumulated_data.entry(source_id).or_default().actions += 1;
        }
    } else if after_exit && event.effect.effect_id == effect_id::ABILITYACTIVATE && is_training_dummy_fight(enc) {
        enc.metrics.grace_actions.push(event.source_entity.log_id);
    }

    let is_defense = matches!(
        defense_type,
        defense_type::MISS | defense_type::DODGE | defense_type::PARRY | defense_type::RESIST | defense_type::DEFLECT
    );

    // Source accumulation
    {
        let source = enc
            .metrics
            .accumulated_data
            .entry(event.source_entity.log_id)
            .or_default();

        if event.details.dmg_amount > 0 && event.source_entity.log_id != event.target_entity.log_id {
            source.damage_dealt += event.details.dmg_amount as i64;
            source.damage_dealt_effective += event.details.dmg_effective as i64;
            source.damage_hit_count += 1;
            if event.details.is_crit {
                source.damage_crit_count += 1;
                source.damage_crit_total += event.details.dmg_amount as i64;
            }
            if is_boss(event.target_entity.class_id) {
                source.damge_dealt_boss += event.details.dmg_amount as i64;
            }
        }

        if event.details.heal_amount > 0 {
            source.healing_done += event.details.heal_amount as i64;
            source.healing_effective += event.details.heal_effective as i64;
            source.heal_count += 1;
            if event.details.is_crit {
                source.heal_crit_count += 1;
            }
        }

        // Floored at 0, like the in-game threat table (cloak-outs, threat drops)
        source.threat_generated = (source.threat_generated + event.details.threat as f64).max(0.0);

        if event.effect.effect_id == effect_id::ABILITYACTIVATE
            && enc.enter_combat_time.is_some_and(|t| event.timestamp >= t)
            && enc.exit_combat_time.is_none_or(|t| t >= event.timestamp)
        {
            source.actions += 1;
            if crate::game_data::INTERRUPT_ABILITIES.contains(&event.action.action_id) {
                source.interrupt_casts += 1;
            }
        }

        if event.effect.effect_id == effect_id::TAUNT {
            source.taunt_count += 1;
        }
    }

    // Target accumulation
    {
        let target = enc
            .metrics
            .accumulated_data
            .entry(event.target_entity.log_id)
            .or_default();

        // Count all incoming attacks (hits + full avoidances) for defense %.
        if is_defense || event.details.dmg_amount > 0 {
            target.attacks_received += 1;
        }
        if is_defense {
            target.defense_count += 1;
        }

        if event.details.dmg_amount > 0 {
            target.damage_received += event.details.dmg_amount as i64;
            target.damage_received_effective += event.details.dmg_effective as i64;
            target.damage_absorbed += event.details.dmg_absorbed as i64;
            // Only hits that land can proc a shield roll, so this is
            // the correct denominator for shield %.
            target.hits_received += 1;

            if defense_type == defense_type::SHIELD {
                target.shield_roll_count += 1;
                target.shield_roll_absorbed += event.details.dmg_absorbed as i64;
            }
        }

        if event.details.heal_amount > 0 {
            target.healing_received += event.details.heal_amount as i64;
            target.healing_received_effective += event.details.heal_effective as i64;
        }
    }

    // Target fallback for players without TargetSet coverage (enemy frames)
    if event.details.dmg_amount > 0
        && event.source_entity.log_id != event.target_entity.log_id
        && let Some(p) = enc.roster.players.get_mut(&event.source_entity.log_id)
    {
        p.last_offensive_target_id = event.target_entity.log_id;
    }

    // Per-source incoming damage for the local player (Incoming Damage overlay)
    if event.details.dmg_amount > 0
        && event.target_entity.log_id == local_player_id
        && event.source_entity.log_id != local_player_id
    {
        enc.metrics
            .incoming_damage
            .record(event.timestamp, event.source_entity.log_id, event.details.dmg_effective);
    }
}

/// Training dummy fight: dummy definition active or a known dummy NPC present.
fn is_training_dummy_fight(enc: &CombatEncounter) -> bool {
    use crate::game_data::{ContentType, lookup_boss};
    enc.active_boss_definition()
        .is_some_and(|def| def.area_type == crate::dsl::AreaType::TrainingDummy)
        || enc
            .roster
            .npcs
            .values()
            .any(|npc| lookup_boss(npc.class_id).is_some_and(|i| i.content_type == ContentType::TrainingDummy))
}
