use serde::{Deserialize, Serialize};

use crate::{ChallengeColumns, ComparisonOp, EntityFilter};

// ═══════════════════════════════════════════════════════════════════════════
// Challenge Definition
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChallengeDefinition {
    /// Auto-generated from name if empty
    pub id: String,

    /// Must be unique within the encounter
    pub name: String,

    /// Defaults to name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub metric: ChallengeMetric,

    /// AND'd
    #[serde(default)]
    pub conditions: Vec<ChallengeCondition>,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub enabled: bool,

    /// None = default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "crate::schema::Columns"))]
    pub columns: ChallengeColumns,

    /// Empty = all. Non-matching challenges are dropped at combat start
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,

    /// A window starts on phase entry, counter or HP range becoming active
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub per_occurrence: bool,

    /// Counts toward the History personal bests; off for call-out challenges
    /// where any value is a mistake (damage into a shield that must hold)
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub personal_best: bool,

    /// Challenge slug on parsely.io (`challenge` in `/api/metadata`), for percentile ratings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely: Option<String>,
}

// ═══════════════════════════════════════════════════════════════════════════
// Metrics
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChallengeMetric {
    Damage,
    Healing,
    EffectiveHealing,
    DamageTaken,
    HealingTaken,
    AbilityCount,
    EffectCount,

    /// Peak charges between apply and remove, summed across windows
    EffectStacks,
    DamageAbsorbed,
    InterruptCount,
}

// ═══════════════════════════════════════════════════════════════════════════
// Conditions
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum ChallengeCondition {
    Phase {
        /// Any match = true
        phase_ids: Vec<String>,
    },
    Source {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },
    Target {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },
    /// Any of these ability IDs
    Ability { ability_ids: Vec<u64> },
    /// Any of these effect IDs
    Effect { effect_ids: Vec<u64> },
    Counter {
        counter_id: String,
        operator: ComparisonOp,
        value: u32,
    },
    BossHpRange {
        /// Inclusive; None = no minimum
        #[serde(default)]
        min_hp: Option<f32>,
        /// Inclusive; None = no maximum
        #[serde(default)]
        max_hp: Option<f32>,
        /// None = any tracked boss
        #[serde(default)]
        npc_id: Option<i64>,
    },
}

// ═══════════════════════════════════════════════════════════════════════════
// Impl Blocks
// ═══════════════════════════════════════════════════════════════════════════

impl ChallengeDefinition {
    pub fn has_phase_condition(&self) -> bool {
        self.conditions
            .iter()
            .any(|c| matches!(c, ChallengeCondition::Phase { .. }))
    }

    pub fn phase_ids(&self) -> Option<&[String]> {
        self.conditions.iter().find_map(|c| match c {
            ChallengeCondition::Phase { phase_ids } => Some(phase_ids.as_slice()),
            _ => None,
        })
    }
}

impl ChallengeMetric {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::Healing => "Healing",
            Self::EffectiveHealing => "Effective Healing",
            Self::DamageTaken => "Damage Taken",
            Self::HealingTaken => "Healing Taken",
            Self::AbilityCount => "Ability Count",
            Self::EffectCount => "Effect Count",
            Self::EffectStacks => "Effect Stacks",
            Self::DamageAbsorbed => "Damage Absorbed",
            Self::InterruptCount => "Interrupt Count",
        }
    }

    pub fn all() -> &'static [ChallengeMetric] {
        &[
            Self::Damage,
            Self::Healing,
            Self::EffectiveHealing,
            Self::DamageTaken,
            Self::HealingTaken,
            Self::AbilityCount,
            Self::EffectCount,
            Self::EffectStacks,
            Self::DamageAbsorbed,
            Self::InterruptCount,
        ]
    }
}

impl ChallengeCondition {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Phase { .. } => "Phase",
            Self::Source { .. } => "Source",
            Self::Target { .. } => "Target",
            Self::Ability { .. } => "Ability",
            Self::Effect { .. } => "Effect",
            Self::Counter { .. } => "Counter",
            Self::BossHpRange { .. } => "Boss HP Range",
        }
    }
}
