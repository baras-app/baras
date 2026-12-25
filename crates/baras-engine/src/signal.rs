use crate::intern::{IStr, resolve};
use crate::log::{Entity, EntityType};
use chrono::NaiveDateTime;

/// One side of what happened
#[derive(Debug, Clone, Copy)]
pub struct Party {
    /// Of this one player, companion or NPC; 0 for none
    pub id: i64,
    /// Of its kind; 0 for players
    pub npc_id: i64,
    pub entity_type: EntityType,
    pub(crate) name: IStr,
}

impl Party {
    /// In the game's language; empty for none
    pub fn name(&self) -> &'static str {
        resolve(self.name)
    }
}

impl From<&Entity> for Party {
    fn from(entity: &Entity) -> Self {
        Self {
            id: entity.log_id,
            npc_id: entity.class_id,
            entity_type: entity.entity_type,
            name: entity.name,
        }
    }
}

#[cfg(test)]
impl Party {
    pub(crate) fn player(id: i64) -> Self {
        Self {
            id,
            npc_id: 0,
            entity_type: EntityType::Player,
            name: crate::intern::empty_istr(),
        }
    }

    pub(crate) fn npc(id: i64, npc_id: i64) -> Self {
        Self {
            npc_id,
            entity_type: EntityType::Npc,
            ..Self::player(id)
        }
    }

    pub(crate) fn named(self, name: &str) -> Self {
        Self {
            name: crate::intern::intern(name),
            ..self
        }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum GameSignal {
    CombatStarted {
        timestamp: NaiveDateTime,
        encounter_id: u64,
    },
    CombatEnded {
        timestamp: NaiveDateTime,
        /// As the summary records it (the kill on a victory trigger); `timestamp` is when the end was detected
        end_time: NaiveDateTime,
        encounter_id: u64,
        /// Kill targets dead or victory trigger fired; false for wipes, timeouts and area exits
        success: bool,
    },
    EntityDeath {
        entity: Party,
        /// Source of the Death event; 0 when the death was inferred from HP reaching 0
        killer_id: i64,
        timestamp: NaiveDateTime,
    },
    EntityRevived {
        entity: Party,
        timestamp: NaiveDateTime,
    },
    NpcFirstSeen {
        entity: Party,
        timestamp: NaiveDateTime,
    },
    EffectApplied {
        effect_id: i64,
        effect_name: IStr,
        action_id: i64,
        action_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
        charges: Option<u8>,
    },
    EffectRemoved {
        effect_id: i64,
        effect_name: IStr,
        /// May be blank
        action_id: i64,
        action_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
    },
    EffectChargesChanged {
        effect_id: i64,
        effect_name: IStr,
        action_id: i64,
        action_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
        charges: u8,
    },

    /// Resource type is not tracked.
    ResourceSpent {
        source: Party,
        amount: f32,
        timestamp: NaiveDateTime,
    },

    AbilityActivated {
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
    },

    /// An NPC's cast ended early: FailedEffect, AbilityInterrupt or AbilityCancel on its ability
    AbilityFailed {
        ability_id: i64,
        source: Party,
        timestamp: NaiveDateTime,
    },
    DamageTaken {
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
        /// Damage absorbed by boss shields
        absorbed: i32,
        /// 0 = normal hit; see `game_data::defense_type`
        defense_type_id: i64,
        is_crit: bool,
    },
    HealingDone {
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        is_crit: bool,
        timestamp: NaiveDateTime,
    },
    ThreatModified {
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        threat: f32,
        timestamp: NaiveDateTime,
    },
    TargetChanged {
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
    },

    /// TARGETCLEARED
    TargetCleared {
        source_id: i64,
        timestamp: NaiveDateTime,
    },

    /// Crossed the area's `[area.timer_start]` region
    OperationTimerStart {
        entity_id: i64,
        timestamp: NaiveDateTime,
    },

    /// The group reset the area. `run_started` is the run clock start when that already happened (the start region is
    /// often crossed before any NPC is seen).
    InstanceReset {
        run_started: Option<NaiveDateTime>,
        timestamp: NaiveDateTime,
    },
    AreaEntered {
        area_id: i64,
        area_name: String,
        difficulty_id: i64,
        difficulty_name: String,
        timestamp: NaiveDateTime,
    },
    PlayerInitialized {
        entity_id: i64,
        name: IStr,
        timestamp: NaiveDateTime,
    },

    /// Fires for all players, not just local
    DisciplineChanged {
        entity_id: i64,
        class_id: i64,
        discipline_id: i64,
        timestamp: NaiveDateTime,
    },

    // ─── Boss Encounter Signals ────────────────────────────────────────────────
    BossEncounterDetected {
        definition_id: String,
        boss_name: String,
        entity_id: i64,
        npc_id: i64,
        boss_npc_class_ids: Vec<i64>,
        timestamp: NaiveDateTime,
    },
    BossHpChanged {
        entity: Party,
        current_hp: i32,
        max_hp: i32,
        old_hp_percent: f32,
        new_hp_percent: f32,
        timestamp: NaiveDateTime,
    },
    PhaseChanged {
        boss_id: String,
        old_phase: Option<String>,
        new_phase: String,
        timestamp: NaiveDateTime,
    },

    /// Either via the phase's end_trigger or by being replaced; the canonical signal for PhaseEnded matching.
    PhaseEndTriggered {
        phase_id: String,
        timestamp: NaiveDateTime,
    },
    CounterChanged {
        counter_id: String,
        old_value: u32,
        new_value: u32,
        timestamp: NaiveDateTime,
    },

    /// Synthesized in the timer feedback loop
    TimerStarted {
        timer_id: String,
        timestamp: NaiveDateTime,
    },

    /// Synthesized in the timer feedback loop
    TimerExpired {
        timer_id: String,
        timestamp: NaiveDateTime,
    },

    /// Synthesized in the timer feedback loop
    TimerCanceled {
        timer_id: String,
        timestamp: NaiveDateTime,
    },
}

impl GameSignal {
    /// Source and target, of a signal that has both
    pub fn parties(&self) -> Option<(Party, Party)> {
        match self {
            Self::AbilityActivated { source, target, .. }
            | Self::EffectApplied { source, target, .. }
            | Self::EffectRemoved { source, target, .. }
            | Self::EffectChargesChanged { source, target, .. }
            | Self::DamageTaken { source, target, .. }
            | Self::HealingDone { source, target, .. }
            | Self::ThreatModified { source, target, .. }
            | Self::TargetChanged { source, target, .. } => Some((*source, *target)),
            _ => None,
        }
    }

    pub fn timestamp(&self) -> NaiveDateTime {
        match self {
            Self::CombatStarted { timestamp, .. }
            | Self::CombatEnded { timestamp, .. }
            | Self::EntityDeath { timestamp, .. }
            | Self::EntityRevived { timestamp, .. }
            | Self::NpcFirstSeen { timestamp, .. }
            | Self::EffectApplied { timestamp, .. }
            | Self::EffectRemoved { timestamp, .. }
            | Self::EffectChargesChanged { timestamp, .. }
            | Self::AbilityActivated { timestamp, .. }
            | Self::AbilityFailed { timestamp, .. }
            | Self::ResourceSpent { timestamp, .. }
            | Self::DamageTaken { timestamp, .. }
            | Self::HealingDone { timestamp, .. }
            | Self::TargetChanged { timestamp, .. }
            | Self::TargetCleared { timestamp, .. }
            | Self::OperationTimerStart { timestamp, .. }
            | Self::InstanceReset { timestamp, .. }
            | Self::AreaEntered { timestamp, .. }
            | Self::PlayerInitialized { timestamp, .. }
            | Self::DisciplineChanged { timestamp, .. }
            | Self::BossEncounterDetected { timestamp, .. }
            | Self::BossHpChanged { timestamp, .. }
            | Self::PhaseChanged { timestamp, .. }
            | Self::PhaseEndTriggered { timestamp, .. }
            | Self::CounterChanged { timestamp, .. }
            | Self::ThreatModified { timestamp, .. }
            | Self::TimerStarted { timestamp, .. }
            | Self::TimerExpired { timestamp, .. }
            | Self::TimerCanceled { timestamp, .. } => *timestamp,
        }
    }
}
