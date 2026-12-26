use crate::serde_defaults::{is_false, is_zero_f32, is_zero_u8};
use crate::{Condition, EffectSelector, EntityFilter, Trigger};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Charge Direction (for modifier triggers)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChargeDirection {
    Increased,
    Decreased,
    #[serde(alias = "refreshed")]
    Neutral,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Modifiers
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectModifier {
    /// None = the effect's duration is `adjust_duration_secs` longer from the start
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Trigger>,

    /// Positive extends, negative reduces
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub adjust_duration_secs: f32,

    /// Only without a trigger: the ability has this many charges more, see `EffectDefinition::max_charges`
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub add_charges: u8,

    /// Times the stacks the trigger's effect now has. Only with a trigger that `has_stacks`
    #[serde(default, skip_serializing_if = "is_false")]
    pub per_stack: bool,

    /// DamageTaken/HealingTaken triggers only
    #[serde(default, skip_serializing_if = "is_false")]
    pub requires_crit: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub refill_duration: bool,

    /// Seconds to ignore the trigger after it last fired, also on the next instance
    #[serde(default, alias = "icd_secs", skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,

    /// The application counts as a firing
    #[serde(default, skip_serializing_if = "is_false")]
    pub icd_from_application: bool,

    /// Same formula as effect duration
    #[serde(default, skip_serializing_if = "is_false")]
    pub icd_affected_by_alacrity: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_duration_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub cancel: bool,

    /// All must be true
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
}

impl EffectModifier {
    pub fn reads_effects(&self) -> bool {
        self.conditions.iter().any(Condition::reads_effects)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Alert Types (shared across effects and timers)
// ─────────────────────────────────────────────────────────────────────────────

/// `Countdown` fires during the last `alert_countdown_secs` with live text; the alerts overlay dedupes by id and drops
/// it at zero
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AlertTrigger {
    #[default]
    None,
    OnApply,
    OnExpire,
    Countdown,
}

impl AlertTrigger {
    pub fn all() -> &'static [AlertTrigger] {
        &[Self::None, Self::OnApply, Self::OnExpire, Self::Countdown]
    }
}

/// Untagged: numbers are IDs, strings a roster alias or name. Match priority: alias, NPC ID, name
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum EntitySelector {
    Id(i64),
    Name(String),
}

impl EntitySelector {
    pub fn from_input(input: &str) -> Self {
        match input.trim().parse::<i64>() {
            Ok(id) => Self::Id(id),
            Err(_) => Self::Name(input.trim().to_string()),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Name(name) => name.clone(),
        }
    }
}

/// Matches the backend's EntityMatcher serialization format
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityMatcher {
    #[serde(default)]
    pub selector: Vec<EntitySelector>,
}

impl EntityMatcher {
    pub fn new(selector: Vec<EntitySelector>) -> Self {
        Self { selector }
    }

    pub fn is_empty(&self) -> bool {
        self.selector.is_empty()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Stack Tracking (for counter-based effect stack monitoring)
// ─────────────────────────────────────────────────────────────────────────────

/// Bypasses the counter's increment/decrement triggers; follows ApplyEffect, ModifyCharges, RemoveEffect instead
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectStackConfig {
    pub effects: Vec<EffectSelector>,
    #[serde(default = "EntityFilter::default_any")]
    pub target: EntityFilter,
    #[serde(default)]
    pub aggregation: StackAggregation,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StackAggregation {
    #[default]
    Max,
    Sum,
    /// 0 if no entity has the effect
    Min,
}

// ─────────────────────────────────────────────────────────────────────────────
// Mitigation / Defense Type
// ─────────────────────────────────────────────────────────────────────────────

/// Maps to the log's `defense_type_id`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MitigationType {
    /// No defense result on the damage line
    Hit,
    Miss,
    Parry,
    Dodge,
    Immune,
    Resist,
    Deflect,
    Shield,
    Absorbed,
    Cover,
    Reflected,
}

impl MitigationType {
    pub fn defense_type_id(self) -> i64 {
        match self {
            Self::Hit => 0,
            Self::Miss => 836045448945502,
            Self::Parry => 836045448945503,
            Self::Dodge => 836045448945505,
            Self::Immune => 836045448945506,
            Self::Resist => 836045448945507,
            Self::Deflect => 836045448945508,
            Self::Shield => 836045448945509,
            Self::Absorbed => 836045448945511,
            Self::Cover => 836045448945510,
            Self::Reflected => 836045448953649,
        }
    }

    pub fn from_defense_type_id(id: i64) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.defense_type_id() == id)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Hit => "Hit",
            Self::Miss => "Miss",
            Self::Parry => "Parry",
            Self::Dodge => "Dodge",
            Self::Immune => "Immune",
            Self::Resist => "Resist",
            Self::Deflect => "Deflect",
            Self::Shield => "Shield",
            Self::Absorbed => "Absorbed",
            Self::Cover => "Cover",
            Self::Reflected => "Reflected",
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::Hit,
        Self::Miss,
        Self::Parry,
        Self::Dodge,
        Self::Immune,
        Self::Resist,
        Self::Deflect,
        Self::Shield,
        Self::Absorbed,
        Self::Cover,
        Self::Reflected,
    ];
}
