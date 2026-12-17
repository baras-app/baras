//! Challenge definition types
//!
//! Challenges are metrics to calculate during boss encounters.
//! They support flexible filtering by phase, source/target entity,
//! ability, effect, counter state, and boss HP ranges.

use serde::{Deserialize, Serialize};

use crate::{ChallengeColumns, ComparisonOp, EntityFilter};

// ═══════════════════════════════════════════════════════════════════════════
// Challenge Definition
// ═══════════════════════════════════════════════════════════════════════════

/// A challenge metric to track during a boss encounter
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeDefinition {
    /// Unique identifier (auto-generated from name if empty)
    pub id: String,

    /// Display name (used for ID generation, must be unique within encounter)
    pub name: String,

    /// Optional in-game display text (defaults to name if not set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Free-text note shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// What metric to accumulate
    pub metric: ChallengeMetric,

    /// All conditions must pass for an event to count (AND logic)
    #[serde(default)]
    pub conditions: Vec<ChallengeCondition>,

    /// Whether this challenge is enabled for display (default: true)
    #[serde(default = "crate::serde_defaults::default_true")]
    pub enabled: bool,

    /// Bar color for this challenge [r, g, b, a] (optional, uses default if not set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,

    /// Which columns to display for this challenge
    #[serde(default)]
    pub columns: ChallengeColumns,

    /// Difficulty tiers this challenge applies to (e.g., ["veteran", "master"]).
    /// Empty = all difficulties. Challenges that don't match the current
    /// encounter difficulty are excluded at combat start — no accumulation
    /// happens and the challenge is not shown in the overlay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,

    /// Keep a separate value per window (phase entry, counter or HP range
    /// becoming active) next to the total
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

/// What value to accumulate for a challenge
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeMetric {
    /// Total damage dealt
    Damage,

    /// Total healing done
    Healing,

    /// Effective healing (healing - overhealing)
    EffectiveHealing,

    /// Total damage received
    DamageTaken,

    /// Total healing received
    HealingTaken,

    /// Count of ability activations
    AbilityCount,

    /// Count of effect applications
    EffectCount,

    /// Sum of max effect stacks per application window
    /// Tracks peak charges between apply and remove, then sums across windows
    EffectStacks,

    /// Total damage absorbed by target shields
    DamageAbsorbed,

    /// Count of ability interrupts (player interrupts a specific ability)
    InterruptCount,
}

// ═══════════════════════════════════════════════════════════════════════════
// Conditions
// ═══════════════════════════════════════════════════════════════════════════

/// A condition that must be met for an event to count toward a challenge
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum ChallengeCondition {
    /// Only during specified phase(s)
    Phase {
        /// Phase IDs that match (any of these)
        phase_ids: Vec<String>,
    },

    /// Event source must match
    Source {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },

    /// Event target must match
    Target {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },

    /// Specific ability ID(s)
    Ability { ability_ids: Vec<u64> },

    /// Specific effect ID(s)
    Effect { effect_ids: Vec<u64> },

    /// Counter must meet threshold
    Counter {
        counter_id: String,
        operator: ComparisonOp,
        value: u32,
    },

    /// Boss HP must be within range
    BossHpRange {
        /// Minimum HP (inclusive), None = no minimum
        #[serde(default)]
        min_hp: Option<f32>,
        /// Maximum HP (inclusive), None = no maximum
        #[serde(default)]
        max_hp: Option<f32>,
        /// Specific NPC to check (None = any tracked boss)
        #[serde(default)]
        npc_id: Option<i64>,
    },
}

// ═══════════════════════════════════════════════════════════════════════════
// Impl Blocks
// ═══════════════════════════════════════════════════════════════════════════

impl ChallengeDefinition {
    /// Check if this challenge has a phase condition
    pub fn has_phase_condition(&self) -> bool {
        self.conditions
            .iter()
            .any(|c| matches!(c, ChallengeCondition::Phase { .. }))
    }

    /// Get the phase IDs this challenge is restricted to (if any)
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
