use serde::{Deserialize, Serialize};

use crate::{Condition, CounterCondition, Trigger};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PhaseDefinition {
    /// Auto-generated from name if empty
    pub id: String,

    /// Must be unique within the encounter
    pub name: String,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub enabled: bool,

    /// Defaults to name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Editor only; never read at runtime
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(alias = "trigger")]
    pub start_trigger: Trigger,

    /// None = ends when another phase starts
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_trigger: Option<Trigger>,

    /// Must immediately precede this one (walker_2 after kephess_1)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preceded_by: Option<String>,

    /// AND'd
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,

    /// DEPRECATED: use `conditions` with `counter_compare`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_condition: Option<CounterCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resets_counters: Vec<String>,

    /// Empty = all. Skipped elsewhere, so timers conditioned on this phase don't fire there either
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,
}
