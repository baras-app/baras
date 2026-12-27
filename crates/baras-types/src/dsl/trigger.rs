use crate::EffectHolder;
use crate::serde_defaults::is_zero_f32;
use crate::{
    AbilitySelector, AttackType, DamageKind, EffectSelector, EntityFilter, EntitySelector, MitigationType,
    PositionConstraint, StackDirection,
};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Trigger Types (shared across timers, phases, counters)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    // ─── Combat State [TPC] ────────────────────────────────────────────────
    #[default]
    CombatStart,
    /// Counters, victory and effect modifiers only
    CombatEnd,

    // ─── Abilities & Effects [TPC] ─────────────────────────────────────────
    AbilityCast {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default = "EntityFilter::default_any")]
        source: EntityFilter,
        #[serde(default = "EntityFilter::default_any")]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    EffectApplied {
        #[serde(default)]
        effects: Vec<EffectSelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    EffectRemoved {
        #[serde(default)]
        effects: Vec<EffectSelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    DamageTaken {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        /// Empty matches any hit result
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mitigation: Vec<MitigationType>,
        /// Effect modifiers only, as `attack_type`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        damage_kind: Option<DamageKind>,
        /// Empty matches any
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attack_type: Vec<AttackType>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    DamageDealt {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mitigation: Vec<MitigationType>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        damage_kind: Option<DamageKind>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attack_type: Vec<AttackType>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    HealingTaken {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    HealingDealt {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default)]
        source: EntityFilter,
        #[serde(default)]
        target: EntityFilter,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    #[serde(alias = "charges_changed")]
    StacksChanged {
        #[serde(default)]
        effects: Vec<EffectSelector>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<StackDirection>,
        #[serde(default = "EntityFilter::default_any", skip_serializing_if = "EntityFilter::is_any")]
        source: EntityFilter,
        #[serde(default = "EntityFilter::default_any", skip_serializing_if = "EntityFilter::is_any")]
        target: EntityFilter,
    },
    #[serde(alias = "self_charges_changed")]
    SelfStacksChanged {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<StackDirection>,
    },
    /// The effect holder lands a killing blow. Modifiers only
    KillingBlow,
    /// The caster of the effect began to cast one of these and did not finish, for whatever reason. Modifiers only
    CastCanceled {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
    },
    /// Someone died with one of these effects of the player's on them, whoever killed them. Modifiers only
    TargetDied {
        #[serde(default)]
        effects: Vec<EffectSelector>,
    },

    /// Resource type is ignored; only the magnitude matters
    ResourceSpent {
        /// If > 0, scales the duration adjustment by `amount_spent / per_amount` (+1s per 10 energy). 0 = flat
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        per_amount: f32,
    },
    ThreatModified {
        #[serde(default)]
        abilities: Vec<AbilitySelector>,
        #[serde(default = "EntityFilter::default_any")]
        source: EntityFilter,
        #[serde(default = "EntityFilter::default_any")]
        target: EntityFilter,
        /// None = any
        #[serde(default, skip_serializing_if = "Option::is_none")]
        threat_value: Option<f32>,
    },

    /// The local player or their target falls below it. Again only after they were back above. Effects only
    HealthBelow {
        #[serde(default)]
        on: EffectHolder,
        /// 0 to 100
        percent: f32,
    },

    /// As long as the effect's conditions hold, or once as they become true with a `duration_secs`. Effects only
    While,

    // ─── HP Thresholds [TPC] ───────────────────────────────────────────────
    BossHpBelow {
        hp_percent: f32,
        #[serde(default)]
        selector: Vec<EntitySelector>,
    },
    BossHpAbove {
        hp_percent: f32,
        #[serde(default)]
        selector: Vec<EntitySelector>,
    },

    // ─── Entity Lifecycle [TPC] ────────────────────────────────────────────
    NpcAppears {
        #[serde(default)]
        selector: Vec<EntitySelector>,
        /// Checks the NPC's position regardless of the constraint's `entity` field
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    EntityDeath {
        #[serde(default)]
        selector: Vec<EntitySelector>,
        /// Checks the dying entity's position regardless of the constraint's `entity` field
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        position: Vec<PositionConstraint>,
    },
    TargetSet {
        #[serde(default)]
        selector: Vec<EntitySelector>,
        #[serde(default)]
        target: EntityFilter,
    },

    // ─── Phase Events [TPC] ────────────────────────────────────────────────
    /// Phase is entered
    PhaseEntered { phase_id: String },
    /// Phase ends
    PhaseEnded { phase_id: String },
    /// Counters only
    AnyPhaseChange,

    // ─── Counter Events [TP] ───────────────────────────────────────────────
    /// Counter arrives at a value
    CounterReaches { counter_id: String, value: u32 },
    /// Any counter change, not just threshold crossing
    CounterChanges { counter_id: String },

    // ─── Timer Events [T only] ─────────────────────────────────────────────
    /// Another timer expires (chaining)
    TimerExpires { timer_id: String },
    /// Another timer starts (for cancellation)
    TimerStarted { timer_id: String },
    /// A timer was canceled
    TimerCanceled { timer_id: String },

    // ─── Time-based [TP] ───────────────────────────────────────────────────
    /// Seconds since combat start
    TimeElapsed { secs: f32 },

    // ─── System-specific ───────────────────────────────────────────────────
    /// Manual/debug trigger. Timers only
    Manual,
    /// Never fires
    Never,

    // ─── Composition [TPC] ─────────────────────────────────────────────────
    /// OR
    AnyOf { conditions: Vec<Trigger> },
}

impl Trigger {
    pub fn position_constraints(&self) -> &[PositionConstraint] {
        match self {
            Self::AbilityCast { position, .. }
            | Self::EffectApplied { position, .. }
            | Self::EffectRemoved { position, .. }
            | Self::DamageTaken { position, .. }
            | Self::DamageDealt { position, .. }
            | Self::HealingTaken { position, .. }
            | Self::HealingDealt { position, .. }
            | Self::NpcAppears { position, .. }
            | Self::EntityDeath { position, .. } => position,
            _ => &[],
        }
    }

    pub fn supports_position(&self) -> bool {
        matches!(
            self,
            Self::AbilityCast { .. }
                | Self::EffectApplied { .. }
                | Self::EffectRemoved { .. }
                | Self::DamageTaken { .. }
                | Self::DamageDealt { .. }
                | Self::HealingTaken { .. }
                | Self::HealingDealt { .. }
                | Self::NpcAppears { .. }
                | Self::EntityDeath { .. }
        )
    }

    pub fn with_position(mut self, constraints: Vec<PositionConstraint>) -> Self {
        match &mut self {
            Self::AbilityCast { position, .. }
            | Self::EffectApplied { position, .. }
            | Self::EffectRemoved { position, .. }
            | Self::DamageTaken { position, .. }
            | Self::DamageDealt { position, .. }
            | Self::HealingTaken { position, .. }
            | Self::HealingDealt { position, .. }
            | Self::NpcAppears { position, .. }
            | Self::EntityDeath { position, .. } => *position = constraints,
            _ => {}
        }
        self
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::CombatStart => "Combat Start",
            Self::CombatEnd => "Combat End",
            Self::AbilityCast { .. } => "Ability Cast",
            Self::EffectApplied { .. } => "Effect Applied",
            Self::EffectRemoved { .. } => "Effect Removed",
            Self::DamageTaken { .. } => "Damage Taken",
            Self::DamageDealt { .. } => "Damage Dealt",
            Self::HealingTaken { .. } => "Healing Taken",
            Self::HealingDealt { .. } => "Healing Dealt",
            Self::StacksChanged { .. } => "Stacks Changed",
            Self::SelfStacksChanged { .. } => "Self Stacks Changed",
            Self::ResourceSpent { .. } => "Resource Spent",
            Self::KillingBlow => "Killing Blow",
            Self::CastCanceled { .. } => "Cast Canceled",
            Self::TargetDied { .. } => "Target Died",
            Self::HealthBelow { .. } => "Health Below",
            Self::While => "Conditions Met",
            Self::ThreatModified { .. } => "Threat Modified",
            Self::BossHpBelow { .. } => "Boss HP Below",
            Self::BossHpAbove { .. } => "Boss HP Above",
            Self::NpcAppears { .. } => "NPC Appears",
            Self::EntityDeath { .. } => "Entity Death",
            Self::TargetSet { .. } => "Target Set",
            Self::PhaseEntered { .. } => "Phase Entered",
            Self::PhaseEnded { .. } => "Phase Ended",
            Self::AnyPhaseChange => "Any Phase Change",
            Self::CounterReaches { .. } => "Counter Reaches",
            Self::CounterChanges { .. } => "Counter Changes",
            Self::TimerExpires { .. } => "Timer Expires",
            Self::TimerStarted { .. } => "Timer Started",
            Self::TimerCanceled { .. } => "Timer Canceled",
            Self::TimeElapsed { .. } => "Time Elapsed",
            Self::Manual => "Manual",
            Self::Never => "Never",
            Self::AnyOf { .. } => "Any Of (OR)",
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::CombatStart => "combat_start",
            Self::CombatEnd => "combat_end",
            Self::AbilityCast { .. } => "ability_cast",
            Self::EffectApplied { .. } => "effect_applied",
            Self::EffectRemoved { .. } => "effect_removed",
            Self::DamageTaken { .. } => "damage_taken",
            Self::DamageDealt { .. } => "damage_dealt",
            Self::HealingTaken { .. } => "healing_taken",
            Self::HealingDealt { .. } => "healing_dealt",
            Self::StacksChanged { .. } => "stacks_changed",
            Self::SelfStacksChanged { .. } => "self_stacks_changed",
            Self::ResourceSpent { .. } => "resource_spent",
            Self::KillingBlow => "killing_blow",
            Self::CastCanceled { .. } => "cast_canceled",
            Self::TargetDied { .. } => "target_died",
            Self::HealthBelow { .. } => "health_below",
            Self::While => "while",
            Self::ThreatModified { .. } => "threat_modified",
            Self::BossHpBelow { .. } => "boss_hp_below",
            Self::BossHpAbove { .. } => "boss_hp_above",
            Self::NpcAppears { .. } => "npc_appears",
            Self::EntityDeath { .. } => "entity_death",
            Self::TargetSet { .. } => "target_set",
            Self::PhaseEntered { .. } => "phase_entered",
            Self::PhaseEnded { .. } => "phase_ended",
            Self::AnyPhaseChange => "any_phase_change",
            Self::CounterReaches { .. } => "counter_reaches",
            Self::CounterChanges { .. } => "counter_changes",
            Self::TimerExpires { .. } => "timer_expires",
            Self::TimerStarted { .. } => "timer_started",
            Self::TimerCanceled { .. } => "timer_canceled",
            Self::TimeElapsed { .. } => "time_elapsed",
            Self::Manual => "manual",
            Self::Never => "never",
            Self::AnyOf { .. } => "any_of",
        }
    }
}
