//! Triggers are events; conditions are state guards that gate whether a trigger may fire

use serde::{Deserialize, Serialize};

use super::counter::ComparisonOp;
use crate::Discipline;

fn default_gte() -> ComparisonOp {
    ComparisonOp::Gte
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
