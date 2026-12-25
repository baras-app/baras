use crate::game_data::{defense_type, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityKind};
use crate::session::Session;

/// Tank shield procs without an effective amount are the tank's own mitigation, not a cast shield.
pub fn track_shields(event: &CombatEvent, cache: &mut Session) {
    let source_rating = cache
        .player_disciplines
        .get(&event.source_entity.log_id)
        .and_then(|p| p.gear.item_rating);
    let shields = &mut cache.shields;
    shields.clear_credits();
    shields.resolve_recast(event.timestamp);
    let (source, target) = (event.source_entity.log_id, event.target_entity.log_id);
    match event.effect.type_id {
        effect_type_id::EVENT if event.effect.effect_id == effect_id::ABILITYACTIVATE => {
            shields.recast(source, event.action.action_id, event.timestamp);
        }
        effect_type_id::APPLYEFFECT if event.target_entity.entity_type != EntityKind::Empty => {
            if event.effect.effect_id == effect_id::DAMAGE {
                let d = &event.details;
                let natural = d.defense_type_id == defense_type::SHIELD && d.damage_effective == d.damage;
                if d.damage_absorbed > 0 && !natural {
                    shields.attribute(
                        target,
                        d.damage_absorbed as i64,
                        d.damage_effective == 0,
                        event.timestamp,
                    );
                } else if d.damage == 0
                    && d.damage_absorbed == 0
                    && matches!(d.defense_type_id, defense_type::SHIELD | defense_type::REFLECTED)
                {
                    // Fully absorbed by a breaking shield, no amount logged
                    shields.attribute_unlogged_break(target, event.timestamp);
                }
            } else {
                shields.apply(
                    target,
                    event.effect.effect_id,
                    source,
                    event.details.charges,
                    source_rating,
                    event.timestamp,
                );
            }
        }
        effect_type_id::REMOVEEFFECT if event.source_entity.entity_type != EntityKind::Empty => {
            shields.remove(target, event.effect.effect_id, source, event.timestamp);
        }
        _ => {}
    }
}
