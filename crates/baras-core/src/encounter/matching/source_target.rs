use super::trigger_eval::{FilterContext, Party};
use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{EntityFilter, Trigger};
use crate::encounter::matching::EntityFilterMatching;

pub fn matches_source_target_filters(trigger: &Trigger, ctx: &FilterContext, source: Party, target: Party) -> bool {
    let passes = |filter: Option<&EntityFilter>, party: Party| {
        filter.is_none_or(|filter| {
            filter.matches(
                ctx.entities,
                party.id,
                party.entity_type,
                party.name,
                party.npc_id,
                ctx.local_player_id,
                ctx.current_target_id,
                ctx.boss_entity_ids,
                ctx.pvp_factions.as_deref(),
            )
        })
    };
    matches_position_constraints(trigger.position_constraints(), source.pos, target.pos)
        && passes(trigger.source_filter(), source)
        && passes(trigger.target_filter(), target)
}
