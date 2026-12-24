use super::trigger_eval::Party;
use crate::combat_log::EntityType;
use crate::context::IStr;
use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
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
        entity_id: i64,
        entity_type: EntityType,
        npc_id: i64,
        entity_name: String,
        /// Source of the Death event; 0 when the death was inferred from HP reaching 0
        killer_id: i64,
        timestamp: NaiveDateTime,
    },
    EntityRevived {
        entity_id: i64,
        entity_type: EntityType,
        npc_id: i64,
        timestamp: NaiveDateTime,
    },
    NpcFirstSeen {
        entity_id: i64,
        npc_id: i64,
        entity_name: String,
        timestamp: NaiveDateTime,
    },
    EffectApplied {
        effect_id: i64,
        effect_name: IStr,
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_name: IStr,
        source_entity_type: EntityType,
        source_npc_id: i64,
        target_id: i64,
        target_name: IStr,
        target_entity_type: EntityType,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        charges: Option<u8>,
    },
    EffectRemoved {
        effect_id: i64,
        effect_name: IStr,
        /// May be blank
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },
    EffectChargesChanged {
        effect_id: i64,
        effect_name: IStr,
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        charges: u8,
    },

    /// Resource type is not tracked.
    ResourceSpent {
        source_id: i64,
        source_entity_type: EntityType,
        amount: f32,
        timestamp: NaiveDateTime,
    },

    AbilityActivated {
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// An NPC's cast ended early: FailedEffect, AbilityInterrupt or AbilityCancel on its ability
    AbilityFailed {
        ability_id: i64,
        source_id: i64,
        source_npc_id: i64,
        timestamp: NaiveDateTime,
    },
    DamageTaken {
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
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
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        is_crit: bool,
        timestamp: NaiveDateTime,
    },
    ThreatModified {
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        threat: f32,
        timestamp: NaiveDateTime,
    },
    TargetChanged {
        source_id: i64,
        source_entity_type: EntityType,
        source_npc_id: i64,
        source_name: IStr,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// TARGETCLEARED
    TargetCleared { source_id: i64, timestamp: NaiveDateTime },

    /// Crossed the area's `[area.timer_start]` region
    OperationTimerStart { entity_id: i64, timestamp: NaiveDateTime },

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
        definition_idx: usize,
        entity_id: i64,
        npc_id: i64,
        boss_npc_class_ids: Vec<i64>,
        timestamp: NaiveDateTime,
    },
    BossHpChanged {
        entity_id: i64,
        npc_id: i64,
        entity_name: String,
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
    PhaseEndTriggered { phase_id: String, timestamp: NaiveDateTime },
    CounterChanged {
        counter_id: String,
        old_value: u32,
        new_value: u32,
        timestamp: NaiveDateTime,
    },

    /// Synthesized in the timer feedback loop
    TimerStarted { timer_id: String, timestamp: NaiveDateTime },

    /// Synthesized in the timer feedback loop
    TimerExpired { timer_id: String, timestamp: NaiveDateTime },

    /// Synthesized in the timer feedback loop
    TimerCanceled { timer_id: String, timestamp: NaiveDateTime },
}

impl GameSignal {
    /// Positions unset
    pub fn parties(&self) -> Option<(Party, Party)> {
        match self {
            Self::AbilityActivated {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::EffectApplied {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::EffectRemoved {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::DamageTaken {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::HealingDone {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::ThreatModified {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            }
            | Self::TargetChanged {
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            } => Some((
                Party {
                    id: *source_id,
                    entity_type: *source_entity_type,
                    name: *source_name,
                    npc_id: *source_npc_id,
                    pos: None,
                },
                Party {
                    id: *target_id,
                    entity_type: *target_entity_type,
                    name: *target_name,
                    npc_id: *target_npc_id,
                    pos: None,
                },
            )),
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
