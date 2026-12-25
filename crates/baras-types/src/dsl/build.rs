use std::collections::HashSet;

use crate::{Condition, Discipline, EffectHolder, EffectModifier, EffectSelector};

/// The game effects on everyone, as the log has them
pub trait RunningEffects: std::fmt::Debug {
    /// The most stacks of any of `effects` on `holder`; None when none is on. `source`: only those this one cast
    fn stacks_on(&self, holder: i64, effects: &[EffectSelector], source: Option<i64>) -> Option<u8>;
}

/// `RunningEffects` as seen by one player
#[derive(Debug, Clone, Copy)]
pub struct Running<'a> {
    pub effects: &'a dyn RunningEffects,
    pub player_id: Option<i64>,
    pub target_id: Option<i64>,
}

impl Running<'_> {
    fn stacks(self, effects: &[EffectSelector], on: EffectHolder, only_mine: bool) -> Option<u8> {
        let player_id = self.player_id?;
        let holder = match on {
            EffectHolder::Player => player_id,
            EffectHolder::Target => self.target_id?,
        };
        self.effects.stacks_on(holder, effects, only_mine.then_some(player_id))
    }
}

/// What a player plays. The engine and the effect lists both ask it, so a list shows the length the bar will have
#[derive(Debug, Clone, Copy, Default)]
pub struct Build<'a> {
    pub discipline: Option<Discipline>,
    /// Ids of the talents, the tactical and the implants. None = unknown, as for everyone but the local player: they are
    /// never logged
    pub picks: Option<&'a HashSet<String>>,
    /// None = no log, as in the editor: conditions on effects have no answer
    pub running: Option<Running<'a>>,
}

impl Build<'_> {
    /// Empty = true
    pub fn meets_all(self, conditions: &[Condition]) -> bool {
        self.unless_any(conditions, false) == Some(true)
    }

    /// Also true where only a running effect decides and `running` is None
    pub fn may_meet_all(self, conditions: &[Condition]) -> bool {
        self.unless_any(conditions, false) != Some(false)
    }

    /// `decisive` as soon as one answers that, else the opposite. None when an unknown one could still decide
    fn unless_any(self, conditions: &[Condition], decisive: bool) -> Option<bool> {
        let mut result = Some(!decisive);
        for condition in conditions {
            match self.answer(condition) {
                Some(answer) if answer == decisive => return Some(decisive),
                Some(_) => {}
                None => result = None,
            }
        }
        result
    }

    fn answer(self, condition: &Condition) -> Option<bool> {
        Some(match condition {
            Condition::Talent { id } | Condition::Gear { id } => self.picks.is_some_and(|picked| picked.contains(id)),
            Condition::Discipline { disciplines } => self.discipline.is_some_and(|d| disciplines.contains(&d)),
            Condition::EffectActive { effects, on, only_mine } => {
                self.running?.stacks(effects, *on, *only_mine).is_some()
            }
            Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            } => {
                let stacks = self.running?.stacks(effects, *on, *only_mine).unwrap_or(0);
                operator.evaluate(stacks.into(), *value)
            }
            Condition::AllOf { conditions } => self.unless_any(conditions, false)?,
            Condition::AnyOf { conditions } => self.unless_any(conditions, true)?,
            Condition::Not { condition } => !self.answer(condition)?,
            // Encounters only
            Condition::PhaseActive { .. }
            | Condition::CounterCompare { .. }
            | Condition::CounterCompareCounter { .. }
            | Condition::TimerTimeRemaining { .. }
            | Condition::EntitiesSeen { .. }
            | Condition::EntitiesDead { .. } => false,
        })
    }

    /// Of the modifiers without a trigger, that apply from the start
    fn flat_secs(self, modifiers: &[EffectModifier], reads_effects: bool) -> f32 {
        (modifiers.iter())
            .filter(|m| m.trigger.is_none() && m.reads_effects() == reads_effects && self.meets_all(&m.conditions))
            .map(|m| m.adjust_duration_secs)
            .sum()
    }

    /// Before alacrity, and without what running effects add
    pub fn length_secs(self, duration_secs: f32, modifiers: &[EffectModifier]) -> f32 {
        (duration_secs + self.flat_secs(modifiers, false)).max(0.0)
    }

    /// What running effects add to the length right now
    pub fn buff_secs(self, modifiers: &[EffectModifier]) -> f32 {
        self.flat_secs(modifiers, true)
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
