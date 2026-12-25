//! Triggers are events; conditions are state guards that gate whether a trigger may fire

use serde::{Deserialize, Serialize};

use super::counter::ComparisonOp;
use crate::serde_defaults::is_false;
use crate::{Discipline, EffectSelector};

fn default_gte() -> ComparisonOp {
    ComparisonOp::Gte
}

/// Whose effects a condition reads. The player is the caster of the effect on a modifier, else the local player
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EffectHolder {
    #[default]
    Player,
    /// Whom that player has targeted right now
    Target,
}

impl EffectHolder {
    pub const ALL: [Self; 2] = [Self::Player, Self::Target];

    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "Player",
            Self::Target => "Target",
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

    // ─── Player (effects only) ──────────────────────────────────────────────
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

    /// Its answer changes with what the log says, not only with the build
    pub fn reads_effects(&self) -> bool {
        (self.leaves().iter()).any(|c| matches!(c, Self::EffectActive { .. } | Self::EffectStacks { .. }))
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
