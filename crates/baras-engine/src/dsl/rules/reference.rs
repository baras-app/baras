use super::finding::{Finding, Spot};
use super::suggest::hint;
use crate::dsl::{BossEncounterDefinition, Condition, CounterCondition, EntityFilter, EntitySelector};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    Phase,
    Counter,
    Timer,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Counter => "counter",
            Self::Timer => "timer",
        }
    }
}

/// The boss whose ids are known here. `None` when they can't be judged: effects, or an overlay without its bundled file
#[derive(Clone, Copy)]
pub(crate) struct Known<'a>(pub Option<&'a BossEncounterDefinition>);

impl<'a> Known<'a> {
    pub(crate) fn id(self, kind: Kind, id: &str, spot: &Spot, out: &mut Vec<Finding>) {
        let Some(boss) = self.0 else { return };
        let ids: Vec<&str> = match kind {
            Kind::Phase => boss.phases.iter().map(|p| p.id.as_str()).collect(),
            Kind::Counter => boss.counters.iter().map(|c| c.id.as_str()).collect(),
            Kind::Timer => boss.timers.iter().map(|t| t.id.as_str()).collect(),
        };
        if !ids.contains(&id) {
            let message = format!("no {} `{id}` in this boss{}", kind.label(), hint(id, ids));
            out.push(spot.error("unknown-reference", message));
        }
    }

    pub(crate) fn ids(self, kind: Kind, ids: &[String], spot: &Spot, out: &mut Vec<Finding>) {
        for (i, id) in ids.iter().enumerate() {
            self.id(kind, id, &spot.at(i), out);
        }
    }

    fn entity_names(self) -> Option<Vec<&'a str>> {
        self.0
            .map(|boss| boss.entities.iter().map(|e| e.name.as_str()).collect())
    }

    /// A name outside the boss's entities is compared with the name in the log
    pub(crate) fn selectors(self, selectors: &[EntitySelector], spot: &Spot, out: &mut Vec<Finding>) {
        let Some(names) = self.entity_names() else { return };
        for (i, selector) in selectors.iter().enumerate() {
            if let EntitySelector::Name(name) = selector
                && !names.iter().any(|n| n.eq_ignore_ascii_case(name))
            {
                let hint = hint(name, names.iter().copied());
                let code = match hint.is_empty() {
                    true => "unknown-entity",
                    false => "misspelled-entity",
                };
                let message = format!(
                    "`{name}` is none of this boss's entities, so it only matches logs in the same language{hint}"
                );
                out.push(spot.at(i).warning(code, message));
            }
        }
    }

    pub(crate) fn filter(self, filter: &EntityFilter, spot: &Spot, out: &mut Vec<Finding>) {
        if let EntityFilter::Selector(selectors) = filter {
            let spot = spot.key("selector");
            if selectors.is_empty() {
                out.push(spot.error("empty-list", "an empty list matches nobody"));
            }
            self.selectors(selectors, &spot, out);
        }
    }

    pub(crate) fn conditions(self, conditions: &[Condition], spot: &Spot, out: &mut Vec<Finding>) {
        for (i, condition) in conditions.iter().enumerate() {
            self.condition(condition, &spot.at(i), out);
        }
    }

    fn condition(self, condition: &Condition, spot: &Spot, out: &mut Vec<Finding>) {
        match condition {
            Condition::PhaseActive { phase_ids } => {
                let spot = spot.key("phase_ids");
                if phase_ids.is_empty() {
                    out.push(spot.warning("empty-list", "an empty list is always true"));
                }
                self.ids(Kind::Phase, phase_ids, &spot, out);
            }
            Condition::CounterCompare { counter_id, .. } => {
                self.id(Kind::Counter, counter_id, &spot.key("counter_id"), out);
            }
            Condition::CounterCompareCounter {
                counter_id,
                other_counter_id,
                ..
            } => {
                self.id(Kind::Counter, counter_id, &spot.key("counter_id"), out);
                self.id(Kind::Counter, other_counter_id, &spot.key("other_counter_id"), out);
            }
            Condition::TimerTimeRemaining { timer_id, .. } => {
                self.id(Kind::Timer, timer_id, &spot.key("timer_id"), out);
            }
            Condition::EntitiesSeen { selector } | Condition::EntitiesDead { selector } => {
                let Some(names) = self.entity_names() else { return };
                let spot = spot.key("selector");
                for (i, name) in selector
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| !names.contains(&n.as_str()))
                {
                    let message = format!("no entity `{name}` in this boss{}", hint(name, names.iter().copied()));
                    out.push(spot.at(i).error("unknown-reference", message));
                }
            }
            Condition::Discipline { disciplines } => {
                if disciplines.is_empty() {
                    let spot = spot.key("disciplines");
                    out.push(spot.error("empty-list", "an empty list is never true"));
                }
            }
            Condition::Talent { .. }
            | Condition::Gear { .. }
            | Condition::EffectActive { .. }
            | Condition::EffectStacks { .. }
            | Condition::AbilityUsed { .. }
            | Condition::Health { .. } => {
                let message = format!("`{}` only works in effects", condition.type_name());
                out.push(spot.error("never-true", message));
            }
            Condition::AllOf { conditions } => self.conditions(conditions, &spot.key("conditions"), out),
            Condition::AnyOf { conditions } => {
                let spot = spot.key("conditions");
                if conditions.is_empty() {
                    out.push(spot.error("empty-list", "an empty list is never true"));
                }
                self.conditions(conditions, &spot, out);
            }
            Condition::Not { condition } => self.condition(condition, &spot.key("condition"), out),
        }
    }

    pub(crate) fn counter_condition(self, condition: Option<&CounterCondition>, spot: &Spot, out: &mut Vec<Finding>) {
        if let Some(condition) = condition {
            let spot = spot.key("counter_condition").key("counter_id");
            self.id(Kind::Counter, &condition.counter_id, &spot, out);
        }
    }
}
