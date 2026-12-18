use arrow::array::ArrowNativeTypeOp;

use crate::combat_log::{CombatEvent, EntityType};
use crate::effect_type_id;
use crate::encounter::CombatEncounter;

/// A pulled boss shows up within moments of EnterCombat; later means combat began on trash
const TRASH_PULL_MIN_MS: i64 = 2000;

/// A single_instance boss (of a fight that doesn't hold until victory) targeting a player
pub fn detect_boss_pull(enc: &CombatEncounter, event: &CombatEvent) -> bool {
    let npc = &event.source_entity;
    event.effect.effect_id == crate::game_data::effect_id::TARGETSET
        && npc.entity_type == EntityType::Npc
        && event.target_entity.entity_type == EntityType::Player
        && !npc.health.0.is_zero()
        && !enc.roster.prior_dead_npc_log_ids.contains(&npc.log_id)
        && enc.boss_definitions().iter().any(|def| {
            !def.hold_combat_until_victory
                && def
                    .entities
                    .iter()
                    .any(|e| e.single_instance && e.ids.contains(&npc.class_id))
        })
}

/// Detect a boss reset: a new live NPC instance of a `single_instance`
/// entity appearing while a different live instance of the same class is
/// still tracked. Bosses hold one instance id per pull, so a duplicate
/// means the fight reset and was re-pulled (no wipe, no victory).
pub fn detect_boss_reset(enc: &CombatEncounter, event: &CombatEvent) -> bool {
    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        return false;
    }
    let Some(boss) = enc.active_boss_definition() else {
        return false;
    };
    if !enc.ident.holds_until_victory() {
        // ExitCombat isn't suppressed here, so no EnterCombat follows: split on the pull itself
        let npc = &event.source_entity;
        return detect_boss_pull(enc, event)
            && enc
                .roster
                .npcs
                .get(&npc.log_id)
                .is_some_and(|n| n.first_seen_at == Some(event.timestamp))
            && enc
                .roster
                .npcs
                .values()
                .any(|n| n.class_id == npc.class_id && n.log_id != npc.log_id && !n.is_dead);
    }

    for entity in [&event.source_entity, &event.target_entity] {
        if entity.entity_type != EntityType::Npc
            || entity.health.0.is_zero()
            || enc.roster.npcs.contains_key(&entity.log_id)
            || enc.roster.prior_dead_npc_log_ids.contains(&entity.log_id)
        {
            continue;
        }
        let flagged = boss
            .entities
            .iter()
            .any(|e| e.single_instance && e.ids.contains(&entity.class_id));
        if flagged
            && enc
                .roster
                .npcs
                .values()
                .any(|npc| npc.class_id == entity.class_id && !npc.is_dead)
        {
            return true;
        }
    }
    false
}

/// A `single_instance` boss engaging while the raid has been fighting the pack before it
/// (Operations Chief): the boss first showed up well after combat began, where a real pull
/// touches him at EnterCombat. The pull starts here, not at the trash's EnterCombat.
pub fn detect_pull_during_trash(enc: &CombatEncounter, event: &CombatEvent) -> bool {
    let Some(enter) = enc.lifecycle.enter_combat_time else {
        return false;
    };
    let first_seen = enc
        .roster
        .npcs
        .get(&event.source_entity.log_id)
        .and_then(|n| n.first_seen_at)
        .unwrap_or(event.timestamp);
    !enc.ident.boss_engaged
        && (first_seen - enter).num_milliseconds() > TRASH_PULL_MIN_MS
        && detect_boss_pull(enc, event)
}

/// The fight so far was the pack before a boss that only now engaged: drop the boss
/// (detected from players targeting it) so this encounter ends as trash.
pub fn demote_to_trash(enc: &mut CombatEncounter) {
    enc.ident.active_boss_idx = None;
    enc.roster.npcs.retain(|_, n| !n.is_boss);
}
