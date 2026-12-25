use super::Players;
use crate::dsl::Condition;

impl Players {
    /// Empty = true
    pub(in crate::effects) fn meet(&self, conditions: &[Condition]) -> bool {
        conditions.iter().all(|condition| self.meets(condition))
    }

    fn meets(&self, condition: &Condition) -> bool {
        match condition {
            Condition::Talent { id } => (self.local_discipline)
                .and_then(|discipline| self.talents.get(&discipline))
                .is_some_and(|picked| picked.contains(id)),
            Condition::Discipline { disciplines } => (self.local_discipline).is_some_and(|d| disciplines.contains(&d)),
            Condition::AllOf { conditions } => self.meet(conditions),
            Condition::AnyOf { conditions } => conditions.iter().any(|c| self.meets(c)),
            Condition::Not { condition } => !self.meets(condition),
            // Encounters only
            Condition::PhaseActive { .. }
            | Condition::CounterCompare { .. }
            | Condition::CounterCompareCounter { .. }
            | Condition::TimerTimeRemaining { .. }
            | Condition::EntitiesSeen { .. }
            | Condition::EntitiesDead { .. } => false,
        }
    }
}
