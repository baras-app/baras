use crate::dsl::Trigger;

/// `matches` judges each branch of an `any_of` alone, with that branch's own filters
pub(in crate::timers) fn any_branch(trigger: &Trigger, matches: &impl Fn(&Trigger) -> bool) -> bool {
    match trigger {
        Trigger::AnyOf { conditions } => conditions.iter().any(|branch| any_branch(branch, matches)),
        _ => matches(trigger),
    }
}
