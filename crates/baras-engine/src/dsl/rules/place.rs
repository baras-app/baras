use std::fmt;

use baras_types::EffectHolder;

use crate::dsl::Trigger;

/// Where a definition uses a trigger
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    TimerStart,
    TimerCancel,
    PhaseStart,
    PhaseEnd,
    CounterChange,
    CounterReset,
    Victory,
    EncounterStart,
    Shield,
    Effect,
    EffectModifier,
}

impl Place {
    /// Read off the matching code: `timers/signals`, `encounter/mechanics`, `signal_processor/trigger_eval.rs`
    /// and `effects/`. An `any_of` is judged by its branches.
    pub fn can_fire(self, trigger: &Trigger) -> bool {
        use Trigger as T;
        match trigger {
            T::Never | T::AnyOf { .. } => return true,
            T::ChargesChanged { .. } | T::HealingDealt { .. } => {
                return matches!(self, Self::Effect | Self::EffectModifier);
            }
            T::While => return self == Self::Effect,
            T::HealthBelow { on, .. } => return self == Self::Effect && *on != EffectHolder::HitTarget,
            T::SelfChargesChanged { .. }
            | T::ResourceSpent { .. }
            | T::KillingBlow
            | T::CastCanceled { .. }
            | T::TargetDied { .. } => return self == Self::EffectModifier,
            _ => {}
        }
        // Combat start and end are signalled after phases, counters, shields and victory had their turn
        match self {
            Self::TimerStart => !matches!(trigger, T::CombatEnd),
            Self::TimerCancel => !matches!(trigger, T::CombatStart),
            Self::PhaseStart => !matches!(trigger, T::CombatEnd | T::Manual),
            Self::PhaseEnd | Self::CounterChange | Self::Shield => !matches!(
                trigger,
                T::CombatStart | T::CombatEnd | T::TimeElapsed { .. } | T::Manual
            ),
            Self::CounterReset => !matches!(trigger, T::CombatStart | T::TimeElapsed { .. } | T::Manual),
            Self::Victory => !matches!(
                trigger,
                T::CombatStart
                    | T::TimeElapsed { .. }
                    | T::Manual
                    | T::TimerExpires { .. }
                    | T::TimerStarted { .. }
                    | T::TimerCanceled { .. }
            ),
            Self::EncounterStart => matches!(
                trigger,
                T::AbilityCast { .. }
                    | T::EffectApplied { .. }
                    | T::EffectRemoved { .. }
                    | T::DamageTaken { .. }
                    | T::DamageDealt { .. }
                    | T::ThreatModified { .. }
                    | T::TargetSet { .. }
            ),
            Self::Effect => matches!(
                trigger,
                T::AbilityCast { .. }
                    | T::EffectApplied { .. }
                    | T::EffectRemoved { .. }
                    | T::DamageTaken { .. }
                    | T::DamageDealt { .. }
                    | T::HealingTaken { .. }
            ),
            Self::EffectModifier => matches!(
                trigger,
                T::CombatEnd
                    | T::AbilityCast { .. }
                    | T::EffectApplied { .. }
                    | T::EffectRemoved { .. }
                    | T::DamageTaken { .. }
                    | T::DamageDealt { .. }
                    | T::HealingTaken { .. }
            ),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TimerStart => "as a timer's trigger",
            Self::TimerCancel => "as a timer's cancel trigger",
            Self::PhaseStart => "as the start of a phase",
            Self::PhaseEnd => "as the end of a phase",
            Self::CounterChange => "to change a counter",
            Self::CounterReset => "to reset a counter",
            Self::Victory => "as a victory trigger",
            Self::EncounterStart => "as an encounter trigger",
            Self::Shield => "for a shield",
            Self::Effect => "as an effect's trigger",
            Self::EffectModifier => "in an effect modifier",
        })
    }
}
