use super::EntityFilterMatching;
use super::trigger_eval::FilterContext;
use crate::dsl::Trigger;
use crate::dsl::triggers::matches_position_constraints;
use crate::signal::Party;

/// Positions are the last known ones
pub fn matches_source_target_filters(trigger: &Trigger, ctx: &FilterContext, source: Party, target: Party) -> bool {
    in_position(trigger, ctx, source.id, target.id) && filters_match(trigger, ctx, source, target)
}

/// An entity without a known position fails any constraint
pub(crate) fn in_position(trigger: &Trigger, ctx: &FilterContext, source_id: i64, target_id: i64) -> bool {
    let constraints = trigger.position_constraints();
    constraints.is_empty()
        || matches_position_constraints(constraints, ctx.position_of(source_id), ctx.position_of(target_id))
}

pub(super) fn filters_match(trigger: &Trigger, ctx: &FilterContext, source: Party, target: Party) -> bool {
    trigger.source_filter().is_none_or(|filter| filter.matches(ctx, source))
        && trigger.target_filter().is_none_or(|filter| filter.matches(ctx, target))
}
