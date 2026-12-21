use super::trigger_eval::Party;
use crate::combat_log::EntityType;
use crate::context::IStr;
use chrono::NaiveDateTime;

/// Signals emitted by the EventProcessor for cross-cutting concerns.
/// These represent "interesting things that happened" at a higher level
/// than raw log events.
#[derive(Debug, Clone)]
pub enum GameSignal {
    // Combat lifecycle
    CombatStarted {
        timestamp: NaiveDateTime,
        encounter_id: u64,
    },
    CombatEnded {
        timestamp: NaiveDateTime,
        /// When the fight ended as its summary records it (the kill on a
        /// victory trigger); `timestamp` is when the end was detected
        end_time: NaiveDateTime,
        encounter_id: u64,
        /// True if the encounter was a kill (kill targets dead or victory trigger fired).
        /// False for wipes, timeouts, and area-exit terminations.
        success: bool,
    },

    // Entity state changes
    EntityDeath {
        entity_id: i64,
        entity_type: EntityType,
        /// NPC class/template ID (0 for players)
        npc_id: i64,
        entity_name: String,
        /// Log id of the entity credited with the kill (source of the Death event).
        /// 0 when the death was inferred from HP reaching 0 rather than a Death event.
        killer_id: i64,
        timestamp: NaiveDateTime,
    },
    EntityRevived {
        entity_id: i64,
        entity_type: EntityType,
        /// NPC class/template ID (0 for players)
        npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// NPC is first seen in the current encounter (for add spawn detection)
    NpcFirstSeen {
        entity_id: i64,
        /// NPC class/template ID
        npc_id: i64,
        entity_name: String,
        timestamp: NaiveDateTime,
    },

    // Effect tracking
    EffectApplied {
        effect_id: i64,
        effect_name: IStr,
        /// The ability/action that caused this effect
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_name: IStr,
        source_entity_type: EntityType,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_name: IStr,
        target_entity_type: EntityType,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        /// Initial charges (if applicable, from log)
        charges: Option<u8>,
    },
    EffectRemoved {
        effect_id: i64,
        effect_name: IStr,
        /// The ability/action on the RemoveEffect line (may be blank)
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },
    /// Effect charges/stacks changed (ModifyCharges event)
    EffectChargesChanged {
        effect_id: i64,
        effect_name: IStr,
        /// The ability/action that caused this charge change
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        /// New charge count
        charges: u8,
    },

    // Ability activation (for timer triggers and raid frame registration)
    /// Entity spent a resource (energy/Force/heat/ammo…). Resource type is not tracked.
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
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// An NPC's cast ended early: FailedEffect, AbilityInterrupt or AbilityCancel on its ability
    AbilityFailed {
        ability_id: i64,
        source_id: i64,
        /// NPC class/template ID of source
        source_npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// Damage taken (for tank buster detection, etc.)
    DamageTaken {
        /// The ability that dealt damage
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        /// Damage absorbed by boss shields (0 if none)
        absorbed: i32,
        /// Defense result ID (0 = normal hit). Maps to `game_data::defense_type` constants.
        defense_type_id: i64,
        /// Whether this was a critical hit
        is_crit: bool,
    },

    /// Healing done (for effect refresh on heal completion)
    HealingDone {
        /// The ability that healed
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        is_crit: bool,
        timestamp: NaiveDateTime,
    },

    /// Threat modified (MODIFYTHREAT or TAUNT effect)
    ThreatModified {
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        /// NPC class/template ID of source (0 for players/companions)
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID of target (0 for players/companions)
        target_npc_id: i64,
        /// Raw threat value from the combat log event
        threat: f32,
        timestamp: NaiveDateTime,
    },

    /// Entity changed their target (TARGETSET effect)
    TargetChanged {
        source_id: i64,
        source_entity_type: EntityType,
        /// NPC class/template ID of source (for timer triggers when NPC targets player)
        source_npc_id: i64,
        source_name: IStr,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        /// NPC class/template ID (for boss detection)
        target_npc_id: i64,
        timestamp: NaiveDateTime,
    },

    /// Entity cleared their target (TARGETCLEARED effect)
    TargetCleared { source_id: i64, timestamp: NaiveDateTime },

    /// A player crossed the area's `[area.timer_start]` region.
    OperationTimerStart { entity_id: i64, timestamp: NaiveDateTime },

    /// The area being played was re-entered as a new instance (the group
    /// reset it). `run_started` is its run clock start when that already
    /// happened (the start region is often crossed before any NPC is seen).
    InstanceReset {
        run_started: Option<NaiveDateTime>,
        timestamp: NaiveDateTime,
    },

    // Area transitions
    AreaEntered {
        area_id: i64,
        area_name: String,
        difficulty_id: i64,
        difficulty_name: String,
        timestamp: NaiveDateTime,
    },

    // Player initialization
    PlayerInitialized {
        entity_id: i64,
        /// Character name
        name: IStr,
        timestamp: NaiveDateTime,
    },

    /// Player discipline detected (fires for ALL players, not just local)
    DisciplineChanged {
        entity_id: i64,
        class_id: i64,
        discipline_id: i64,
        timestamp: NaiveDateTime,
    },

    // ─── Boss Encounter Signals ────────────────────────────────────────────────
    /// A boss encounter was detected (first boss NPC seen in combat).
    /// Emitted once per combat when a known boss NPC is first encountered.
    BossEncounterDetected {
        /// The definition ID (e.g., "apex_vanguard")
        definition_id: String,
        /// Display name of the boss encounter
        boss_name: String,
        /// Index into SessionCache.boss_definitions
        definition_idx: usize,
        /// Entity instance ID of the boss NPC that triggered detection
        entity_id: i64,
        /// NPC class/template ID
        npc_id: i64,
        /// All NPC class IDs for this boss encounter (for entity tracking)
        boss_npc_class_ids: Vec<i64>,
        timestamp: NaiveDateTime,
    },

    /// Boss HP has changed (for phase transition detection)
    BossHpChanged {
        entity_id: i64,
        /// NPC class/template ID (for matching against boss definitions)
        npc_id: i64,
        entity_name: String,
        current_hp: i32,
        max_hp: i32,
        /// Previous HP percentage (before this update)
        old_hp_percent: f32,
        /// New HP percentage (after this update)
        new_hp_percent: f32,
        timestamp: NaiveDateTime,
    },

    /// Boss phase has changed
    PhaseChanged {
        boss_id: String,
        old_phase: Option<String>,
        new_phase: String,
        timestamp: NaiveDateTime,
    },

    /// A phase has ended — either via its explicit end_trigger or by being replaced
    /// by another phase. This is the canonical signal for PhaseEnded trigger matching.
    PhaseEndTriggered { phase_id: String, timestamp: NaiveDateTime },

    /// Counter value has changed
    CounterChanged {
        counter_id: String,
        old_value: u32,
        new_value: u32,
        timestamp: NaiveDateTime,
    },

    /// A timer was started (synthesized in the timer feedback loop).
    TimerStarted { timer_id: String, timestamp: NaiveDateTime },

    /// A timer expired (synthesized in the timer feedback loop).
    TimerExpired { timer_id: String, timestamp: NaiveDateTime },

    /// A timer was canceled (synthesized in the timer feedback loop).
    TimerCanceled { timer_id: String, timestamp: NaiveDateTime },
}

impl GameSignal {
    /// The source and target of a signal that has both, positions unset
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

    /// Get the timestamp from any signal variant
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
