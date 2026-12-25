use std::collections::HashSet;

use crate::{Condition, Discipline, EffectModifier};

/// What a player plays. The engine and the effect lists both ask it, so a list shows the length the bar will have
#[derive(Debug, Clone, Copy, Default)]
pub struct Build<'a> {
    pub discipline: Option<Discipline>,
    /// Ids of the talents, the tactical and the implants. None = unknown, as for everyone but the local player: they are
    /// never logged
    pub picks: Option<&'a HashSet<String>>,
}

impl Build<'_> {
    /// Empty = true
    pub fn meets_all(self, conditions: &[Condition]) -> bool {
        conditions.iter().all(|condition| self.meets(condition))
    }

    fn meets(self, condition: &Condition) -> bool {
        match condition {
            Condition::Talent { id } | Condition::Gear { id } => self.picks.is_some_and(|picked| picked.contains(id)),
            Condition::Discipline { disciplines } => self.discipline.is_some_and(|d| disciplines.contains(&d)),
            Condition::AllOf { conditions } => self.meets_all(conditions),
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

    /// Modifiers without a trigger, that apply from the start
    pub fn flat_modifiers(self, modifiers: &[EffectModifier]) -> impl Iterator<Item = &EffectModifier> {
        (modifiers.iter()).filter(move |m| m.trigger.is_none() && self.meets_all(&m.conditions))
    }

    /// Before alacrity
    pub fn length_secs(self, duration_secs: f32, modifiers: &[EffectModifier]) -> f32 {
        let flat: f32 = self.flat_modifiers(modifiers).map(|m| m.adjust_duration_secs).sum();
        (duration_secs + flat).max(0.0)
    }
}

impl Condition {
    /// Every talent, tactical and implant it names
    pub fn pick_ids(&self) -> Vec<&str> {
        match self {
            Self::Talent { id } | Self::Gear { id } => vec![id],
            Self::AllOf { conditions } | Self::AnyOf { conditions } => {
                conditions.iter().flat_map(Self::pick_ids).collect()
            }
            Self::Not { condition } => condition.pick_ids(),
            _ => Vec::new(),
        }
    }
}
