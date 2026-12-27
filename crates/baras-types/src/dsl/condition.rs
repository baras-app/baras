//! Triggers are events; conditions are state guards that gate whether a trigger may fire

use serde::{Deserialize, Serialize};

use super::counter::ComparisonOp;
use crate::serde_defaults::is_false;
use crate::{AbilitySelector, Discipline, EffectSelector};

fn default_gte() -> ComparisonOp {
    ComparisonOp::Gte
}

fn default_lte() -> ComparisonOp {
    ComparisonOp::Lte
}

/// Whose effects or health a condition reads. The player is the caster of the effect on a modifier, else the local player
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EffectHolder {
    #[default]
    Player,
    /// Whom that player has targeted right now
    Target,
    /// Whom the modifier's damage, heal or effect landed on
    HitTarget,
}

impl EffectHolder {
    pub const ALL: [Self; 3] = [Self::Player, Self::Target, Self::HitTarget];

    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "You",
            Self::Target => "Your Target",
            Self::HitTarget => "Hit Target",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    PhaseActive {
        /// Any match = true
        phase_ids: Vec<String>,
    },
    CounterCompare {
        counter_id: String,
        #[serde(default)]
        operator: ComparisonOp,
        value: u32,
    },
    CounterCompareCounter {
        counter_id: String,
        #[serde(default)]
        operator: ComparisonOp,
        other_counter_id: String,
    },

    /// False when the timer is not running; `gte 0.01` tests that it is active
    TimerTimeRemaining {
        timer_id: String,
        #[serde(default = "default_gte")]
        operator: ComparisonOp,
        value: f32,
    },

    // ─── Entity state (encounter NPCs) ──────────────────────────────────────
    /// Bundled victory_conditions only, not user-editable. True when any of these boss entities (by name) has been in
    /// the encounter
    EntitiesSeen { selector: Vec<String> },

    /// True when these boss entities (by name) were seen and every one is dead (death logged, or 0 HP when the line
    /// never came)
    EntitiesDead { selector: Vec<String> },

    // ─── Player (effects only, but for `discipline`) ────────────────────────
    /// Picked for the current discipline. False while the discipline is unknown
    Talent { id: String },
    /// This tactical or legendary implant is picked for the current discipline
    Gear { id: String },
    /// The local player's. False while it is unknown
    Discipline { disciplines: Vec<Discipline> },
    /// The game effect is on, or was removed at this very moment
    EffectActive {
        /// Any match = true
        effects: Vec<EffectSelector>,
        #[serde(default)]
        on: EffectHolder,
        /// Only those the player cast
        #[serde(default, skip_serializing_if = "is_false")]
        only_mine: bool,
    },
    /// 0 when it is not on
    EffectStacks {
        /// The one with the most stacks counts
        effects: Vec<EffectSelector>,
        #[serde(default)]
        on: EffectHolder,
        #[serde(default, skip_serializing_if = "is_false")]
        only_mine: bool,
        #[serde(default = "default_gte")]
        operator: ComparisonOp,
        value: u32,
    },
    /// The player used one of these at most this long ago
    AbilityUsed {
        abilities: Vec<AbilitySelector>,
        within_secs: f32,
    },
    /// As the last log line with that health had it. Never true while it is unknown, also inside `not`
    Health {
        #[serde(default)]
        on: EffectHolder,
        #[serde(default = "default_lte")]
        operator: ComparisonOp,
        /// 0 to 100
        percent: f32,
    },

    // ─── Composition ────────────────────────────────────────────────────────
    /// AND
    AllOf { conditions: Vec<Condition> },
    /// OR
    AnyOf { conditions: Vec<Condition> },
    /// Negation
    Not { condition: Box<Condition> },
}

impl Condition {
    pub fn label(&self) -> &'static str {
        match self {
            Self::PhaseActive { .. } => "Phase Active",
            Self::CounterCompare { .. } => "Counter Compare",
            Self::CounterCompareCounter { .. } => "Counter vs Counter",
            Self::TimerTimeRemaining { .. } => "Timer Time Remaining",
            Self::EntitiesSeen { .. } => "Entities Seen",
            Self::EntitiesDead { .. } => "Entities Dead",
            Self::Talent { .. } => "Talent",
            Self::Gear { .. } => "Gear",
            Self::Discipline { .. } => "Discipline",
            Self::EffectActive { .. } => "Effect Active",
            Self::EffectStacks { .. } => "Effect Stacks",
            Self::AbilityUsed { .. } => "Ability Used",
            Self::Health { .. } => "Health",
            Self::AllOf { .. } => "All Of (AND)",
            Self::AnyOf { .. } => "Any Of (OR)",
            Self::Not { .. } => "Not",
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::PhaseActive { .. } => "phase_active",
            Self::CounterCompare { .. } => "counter_compare",
            Self::CounterCompareCounter { .. } => "counter_compare_counter",
            Self::TimerTimeRemaining { .. } => "timer_time_remaining",
            Self::EntitiesSeen { .. } => "entities_seen",
            Self::EntitiesDead { .. } => "entities_dead",
            Self::Talent { .. } => "talent",
            Self::Gear { .. } => "gear",
            Self::Discipline { .. } => "discipline",
            Self::EffectActive { .. } => "effect_active",
            Self::EffectStacks { .. } => "effect_stacks",
            Self::AbilityUsed { .. } => "ability_used",
            Self::Health { .. } => "health",
            Self::AllOf { .. } => "all_of",
            Self::AnyOf { .. } => "any_of",
            Self::Not { .. } => "not",
        }
    }

    pub fn uses_timer_time_remaining(&self) -> bool {
        match self {
            Self::TimerTimeRemaining { .. } => true,
            Self::AllOf { conditions } | Self::AnyOf { conditions } => {
                conditions.iter().any(|c| c.uses_timer_time_remaining())
            }
            Self::Not { condition } => condition.uses_timer_time_remaining(),
            _ => false,
        }
    }

    /// Those inside `all_of`, `any_of` and `not`, or itself
    fn leaves(&self) -> Vec<&Self> {
        match self {
            Self::AllOf { conditions } | Self::AnyOf { conditions } => {
                conditions.iter().flat_map(Self::leaves).collect()
            }
            Self::Not { condition } => condition.leaves(),
            _ => vec![self],
        }
    }

    /// Names nothing to look for, so it says nothing
    pub fn is_unfilled(&self) -> bool {
        (self.leaves().iter()).any(|c| match c {
            Self::EffectActive { effects, .. } | Self::EffectStacks { effects, .. } => effects.is_empty(),
            Self::AbilityUsed { abilities, .. } => abilities.is_empty(),
            Self::Talent { id } | Self::Gear { id } => id.is_empty(),
            Self::Discipline { disciplines } => disciplines.is_empty(),
            _ => false,
        })
    }

    /// Its answer changes with what the log says, not only with the build
    pub fn reads_effects(&self) -> bool {
        (self.leaves().iter()).any(|c| {
            matches!(
                c,
                Self::EffectActive { .. } | Self::EffectStacks { .. } | Self::AbilityUsed { .. } | Self::Health { .. }
            )
        })
    }

    /// About the player's target, not about themselves
    pub fn asks_target(&self) -> bool {
        (self.leaves().iter()).any(|c| {
            matches!(
                c,
                Self::EffectActive {
                    on: EffectHolder::Target,
                    ..
                } | Self::EffectStacks {
                    on: EffectHolder::Target,
                    ..
                } | Self::Health {
                    on: EffectHolder::Target,
                    ..
                }
            )
        })
    }

    pub fn reads_health(&self) -> bool {
        (self.leaves().iter()).any(|c| matches!(c, Self::Health { .. }))
    }

    /// Every ability it asks about
    pub fn ability_selectors(&self) -> Vec<&AbilitySelector> {
        (self.leaves().into_iter())
            .filter_map(|c| match c {
                Self::AbilityUsed { abilities, .. } => Some(abilities),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// Every game effect it asks about
    pub fn effect_selectors(&self) -> Vec<&EffectSelector> {
        (self.leaves().into_iter())
            .filter_map(|c| match c {
                Self::EffectActive { effects, .. } | Self::EffectStacks { effects, .. } => Some(effects),
                _ => None,
            })
            .flatten()
            .collect()
    }

    pub fn entity_names(&self) -> Vec<&str> {
        match self {
            Self::EntitiesSeen { selector } | Self::EntitiesDead { selector } => {
                selector.iter().map(String::as_str).collect()
            }
            Self::AllOf { conditions } | Self::AnyOf { conditions } => {
                conditions.iter().flat_map(Self::entity_names).collect()
            }
            Self::Not { condition } => condition.entity_names(),
            _ => Vec::new(),
        }
    }
}
