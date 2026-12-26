use crate::game_time::GameTime;
use crate::log::{Entity, EntityKind};
use crate::name::Name;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityRef {
    /// Of this one player, companion or NPC
    pub id: i64,
    /// In the game's language
    pub name: Name,
}

impl From<Party> for EntityRef {
    fn from(party: Party) -> Self {
        Self {
            id: party.id,
            name: party.name,
        }
    }
}

/// One side of what happened
#[derive(Debug, Clone, Copy)]
pub struct Party {
    /// Of this one player, companion or NPC; 0 for none
    pub id: i64,
    /// Of its kind; 0 for players
    pub npc_id: i64,
    pub kind: EntityKind,
    /// In the game's language; empty for none
    pub name: Name,
}

impl From<&Entity> for Party {
    fn from(entity: &Entity) -> Self {
        Self {
            id: entity.id,
            npc_id: entity.npc_id,
            kind: entity.kind,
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
            kind: EntityKind::Player,
            name: Name::default(),
        }
    }

    pub(crate) fn npc(id: i64, npc_id: i64) -> Self {
        Self {
            npc_id,
            kind: EntityKind::Npc,
            ..Self::player(id)
        }
    }

    pub(crate) fn named(self, name: &str) -> Self {
        Self {
            name: crate::name::Name::new(name),
            ..self
        }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Signal {
    CombatStarted {
        timestamp: GameTime,
        fight_id: u64,
    },
    CombatEnded {
        timestamp: GameTime,
        /// As the summary records it (the kill on a victory trigger); `timestamp` is when the end was detected
        end_time: GameTime,
        fight_id: u64,
        /// Kill targets dead or victory trigger fired; false for wipes, timeouts and area exits
        success: bool,
    },
    EntityDeath {
        entity: Party,
        /// Source of the Death event; None when the death was inferred from HP reaching 0
        killer_id: Option<i64>,
        timestamp: GameTime,
    },
    EntityRevived {
        entity: Party,
        timestamp: GameTime,
    },
    NpcFirstSeen {
        entity: Party,
        timestamp: GameTime,
    },
    EffectApplied {
        effect_id: i64,
        effect_name: Name,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        charges: Option<u8>,
    },
    EffectRemoved {
        effect_id: i64,
        effect_name: Name,
        /// May be blank
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
    },
    EffectChargesChanged {
        effect_id: i64,
        effect_name: Name,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        charges: u8,
    },

    /// Resource type is not tracked.
    ResourceSpent {
        source: Party,
        amount: f32,
        timestamp: GameTime,
    },

    AbilityActivated {
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
    },

    /// A player's or an NPC's cast ended early: FailedEffect, AbilityInterrupt or AbilityCancel. A player who interrupts
    /// an NPC logs it with the NPC's ability
    AbilityFailed {
        ability_id: i64,
        source: Party,
        timestamp: GameTime,
    },
    DamageTaken {
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        /// Damage absorbed by boss shields
        absorbed: i32,
        /// 0 = normal hit; see `game_data::defense_type`
        defense_type_id: i64,
        is_crit: bool,
    },
    HealingDone {
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        is_crit: bool,
        timestamp: GameTime,
    },
    ThreatModified {
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        threat: f32,
        timestamp: GameTime,
    },
    TargetChanged {
        source: Party,
        target: Party,
        timestamp: GameTime,
    },

    /// TARGETCLEARED
    TargetCleared {
        source_id: i64,
        timestamp: GameTime,
    },

    /// Crossed the area's `[area.timer_start]` region
    OperationTimerStart {
        entity_id: i64,
        timestamp: GameTime,
    },

    /// The group reset the area. `run_started` is the run clock start when that already happened (the start region is
    /// often crossed before any NPC is seen).
    InstanceReset {
        run_started: Option<GameTime>,
        timestamp: GameTime,
    },
    AreaEntered {
        area_id: i64,
        area_name: String,
        /// None in the open world, and on the first of the two entry lines of an instance
        difficulty_id: Option<i64>,
        difficulty_name: String,
        timestamp: GameTime,
    },
    PlayerInitialized {
        entity_id: i64,
        name: Name,
        timestamp: GameTime,
    },

    /// Fires for all players, not just local
    DisciplineChanged {
        entity_id: i64,
        class_id: i64,
        discipline_id: i64,
        timestamp: GameTime,
    },

    // ─── Boss Encounter Signals ────────────────────────────────────────────────
    BossEncounterDetected {
        definition_id: String,
        boss_name: String,
        entity_id: i64,
        npc_id: i64,
        boss_npc_ids: Vec<i64>,
        timestamp: GameTime,
    },
    BossHpChanged {
        entity: Party,
        current_hp: i32,
        max_hp: i32,
        old_hp_percent: f32,
        new_hp_percent: f32,
        timestamp: GameTime,
    },
    PhaseChanged {
        boss_id: String,
        old_phase: Option<String>,
        new_phase: String,
        timestamp: GameTime,
    },

    /// Either via the phase's end_trigger or by being replaced; the canonical signal for PhaseEnded matching.
    PhaseEndTriggered {
        phase_id: String,
        timestamp: GameTime,
    },
    CounterChanged {
        counter_id: String,
        old_value: u32,
        new_value: u32,
        timestamp: GameTime,
    },

    /// Synthesized in the timer feedback loop
    TimerStarted {
        timer_id: String,
        timestamp: GameTime,
    },

    /// Synthesized in the timer feedback loop
    TimerExpired {
        timer_id: String,
        timestamp: GameTime,
    },

    /// Synthesized in the timer feedback loop
    TimerCanceled {
        timer_id: String,
        timestamp: GameTime,
    },
}

impl Signal {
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

    pub fn timestamp(&self) -> GameTime {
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
