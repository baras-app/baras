use std::collections::HashSet;

use super::Players;
use crate::dsl::Condition;
use crate::game_data::Discipline;

/// What one player plays
#[derive(Clone, Copy)]
struct Build<'a> {
    discipline: Option<Discipline>,
    /// Never logged: only known for the local player
    talents: Option<&'a HashSet<String>>,
}

impl Players {
    /// Asks about the local player. Empty = true
    pub(in crate::effects) fn local_meets(&self, conditions: &[Condition]) -> bool {
        meet(conditions, self.local_build())
    }

    /// Asks about the caster. Empty = true
    pub(in crate::effects) fn caster_meets(&self, caster_id: i64, conditions: &[Condition]) -> bool {
        let build = if self.local_id == Some(caster_id) {
            self.local_build()
        } else {
            Build {
                discipline: self.disciplines.get(&caster_id).copied(),
                talents: None,
            }
        };
        meet(conditions, build)
    }

    fn local_build(&self) -> Build<'_> {
        Build {
            discipline: self.local_discipline,
            talents: self.local_discipline.and_then(|d| self.talents.get(&d)),
        }
    }
}

fn meet(conditions: &[Condition], build: Build) -> bool {
    conditions.iter().all(|condition| meets(condition, build))
}

fn meets(condition: &Condition, build: Build) -> bool {
    match condition {
        Condition::Talent { id } => build.talents.is_some_and(|picked| picked.contains(id)),
        Condition::Discipline { disciplines } => build.discipline.is_some_and(|d| disciplines.contains(&d)),
        Condition::AllOf { conditions } => meet(conditions, build),
        Condition::AnyOf { conditions } => conditions.iter().any(|c| meets(c, build)),
        Condition::Not { condition } => !meets(condition, build),
        // Encounters only
        Condition::PhaseActive { .. }
        | Condition::CounterCompare { .. }
        | Condition::CounterCompareCounter { .. }
        | Condition::TimerTimeRemaining { .. }
        | Condition::EntitiesSeen { .. }
        | Condition::EntitiesDead { .. } => false,
    }
}
