use serde::{Deserialize, Serialize};

use crate::{EffectStackConfig, Trigger};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CounterDefinition {
    /// Auto-generated from name if empty
    pub id: String,

    /// Must be unique within the encounter
    pub name: String,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub enabled: bool,

    /// Defaults to name, then id
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Editor only; never read at runtime
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub increment_on: Trigger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decrement_on: Option<Trigger>,

    /// Default: combat_end
    #[serde(default = "default_reset_trigger")]
    pub reset_on: Trigger,
    #[serde(default)]
    pub initial_value: u32,

    /// DEPRECATED: use decrement_on
    #[serde(default)]
    pub decrement: bool,
    #[serde(default)]
    pub set_value: Option<u32>,

    /// Replaces increment_on/decrement_on with the effect's aggregated stack count
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_effect_stacks: Option<EffectStackConfig>,
}

fn default_reset_trigger() -> Trigger {
    Trigger::CombatEnd
}

// ═══════════════════════════════════════════════════════════════════════════
// Counter Conditions (shared with timers)
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CounterCondition {
    pub counter_id: String,
    #[serde(default)]
    pub operator: ComparisonOp,
    pub value: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOp {
    #[default]
    Eq,
    Lt,
    Gt,
    Lte,
    Gte,
    Ne,
}

impl ComparisonOp {
    pub fn evaluate(&self, left: u32, right: u32) -> bool {
        match self {
            ComparisonOp::Eq => left == right,
            ComparisonOp::Lt => left < right,
            ComparisonOp::Gt => left > right,
            ComparisonOp::Lte => left <= right,
            ComparisonOp::Gte => left >= right,
            ComparisonOp::Ne => left != right,
        }
    }

    pub fn evaluate_f32(&self, left: f32, right: f32) -> bool {
        match self {
            ComparisonOp::Eq => (left - right).abs() < f32::EPSILON,
            ComparisonOp::Lt => left < right,
            ComparisonOp::Gt => left > right,
            ComparisonOp::Lte => left <= right,
            ComparisonOp::Gte => left >= right,
            ComparisonOp::Ne => (left - right).abs() >= f32::EPSILON,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Lte => "\u{2264}",
            Self::Gte => "\u{2265}",
            Self::Ne => "\u{2260}",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Lt => "lt",
            Self::Gt => "gt",
            Self::Lte => "lte",
            Self::Gte => "gte",
            Self::Ne => "ne",
        }
    }

    pub fn from_str_or(s: &str, fallback: Self) -> Self {
        match s {
            "eq" => Self::Eq,
            "lt" => Self::Lt,
            "gt" => Self::Gt,
            "lte" => Self::Lte,
            "gte" => Self::Gte,
            "ne" => Self::Ne,
            _ => fallback,
        }
    }

    pub fn all() -> &'static [ComparisonOp] {
        &[Self::Eq, Self::Lt, Self::Gt, Self::Lte, Self::Gte, Self::Ne]
    }
}
