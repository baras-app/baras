use std::collections::HashMap;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::combat_log::EntityType;
use crate::context::resolve;
use crate::game_data::Discipline;
use crate::signal_processor::GameSignal;

/// One line of signals.ndjson
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalMessage {
    #[serde(flatten)]
    pub signal: Signal,
    pub t: NaiveDateTime,
    /// `encounter_id` of the fight it belongs to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Player,
    Npc,
    Companion,
    Unknown,
}

impl From<EntityType> for EntityKind {
    fn from(t: EntityType) -> Self {
        match t {
            EntityType::Player => Self::Player,
            EntityType::Npc => Self::Npc,
            EntityType::Companion => Self::Companion,
            EntityType::Empty | EntityType::SelfReference => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Signal {
    CombatStarted {
        encounter_id: u64,
    },
    CombatEnded {
        encounter_id: u64,
        success: bool,
    },
    AreaEntered {
        area_id: i64,
        area_name: String,
        difficulty_id: Option<i64>,
        difficulty: Option<String>,
    },
    InstanceReset {
        run_started: Option<NaiveDateTime>,
    },
    LocalPlayer {
        id: i64,
        name: String,
    },
    DisciplineChanged {
        player_id: i64,
        discipline_id: i64,
        discipline: Option<String>,
        class: Option<String>,
    },
    BossDetected {
        boss_id: String,
        boss_name: String,
        npc_id: i64,
    },
    /// Rounded up, so 50 is the moment "below 50%" becomes true and 0 is dead
    BossHpChanged {
        entity_id: i64,
        npc_id: i64,
        name: String,
        percent: u8,
        hp: i32,
        max_hp: i32,
    },
    PhaseChanged {
        boss_id: String,
        from: Option<String>,
        to: String,
    },
    PhaseEnded {
        phase: String,
    },
    CounterChanged {
        counter: String,
        from: u32,
        to: u32,
    },
    EntityDeath {
        entity_id: i64,
        name: String,
        kind: EntityKind,
        /// NPC type; None for players
        npc_id: Option<i64>,
        /// None when the death was read off 0 HP
        killer_id: Option<i64>,
    },
    EntityRevived {
        entity_id: i64,
        kind: EntityKind,
        npc_id: Option<i64>,
    },
}

impl Signal {
    /// About the session, never about one fight
    pub(super) fn is_session_wide(&self) -> bool {
        matches!(
            self,
            Self::AreaEntered { .. }
                | Self::InstanceReset { .. }
                | Self::LocalPlayer { .. }
                | Self::DisciplineChanged { .. }
        )
    }

    pub(super) fn needs_boss(&self) -> bool {
        matches!(
            self,
            Self::BossDetected { .. }
                | Self::BossHpChanged { .. }
                | Self::PhaseChanged { .. }
                | Self::PhaseEnded { .. }
                | Self::CounterChanged { .. }
        )
    }

    pub(super) fn bounds_fight(&self) -> bool {
        matches!(self, Self::CombatStarted { .. } | Self::CombatEnded { .. })
    }
}

fn whole_percent(percent: f32) -> u8 {
    percent.ceil().clamp(0.0, 100.0) as u8
}

fn nonzero(id: i64) -> Option<i64> {
    Some(id).filter(|id| *id != 0)
}

/// The engine repeats the local player and every discipline at each pull; only changes are passed on.
#[derive(Debug, Default)]
pub struct SignalConverter {
    local_player: Option<i64>,
    disciplines: HashMap<i64, i64>,
}

impl SignalConverter {
    /// None for signals that are not public and for repeats
    pub fn convert(&mut self, signal: &GameSignal) -> Option<SignalMessage> {
        let mut t = signal.timestamp();
        let signal = match signal {
            GameSignal::CombatStarted { encounter_id, .. } => Signal::CombatStarted {
                encounter_id: *encounter_id,
            },
            GameSignal::CombatEnded {
                end_time,
                encounter_id,
                success,
                ..
            } => {
                t = *end_time;
                Signal::CombatEnded {
                    encounter_id: *encounter_id,
                    success: *success,
                }
            }
            GameSignal::AreaEntered {
                area_id,
                area_name,
                difficulty_id,
                difficulty_name,
                ..
            } => Signal::AreaEntered {
                area_id: *area_id,
                area_name: area_name.clone(),
                difficulty_id: nonzero(*difficulty_id),
                difficulty: Some(difficulty_name.clone()).filter(|name| !name.is_empty()),
            },
            GameSignal::InstanceReset { run_started, .. } => Signal::InstanceReset {
                run_started: *run_started,
            },
            GameSignal::PlayerInitialized { entity_id, name, .. } => {
                if self.local_player.replace(*entity_id) == Some(*entity_id) {
                    return None;
                }
                Signal::LocalPlayer {
                    id: *entity_id,
                    name: resolve(*name).to_string(),
                }
            }
            GameSignal::DisciplineChanged {
                entity_id,
                discipline_id,
                ..
            } => {
                if self.disciplines.insert(*entity_id, *discipline_id) == Some(*discipline_id) {
                    return None;
                }
                let known = Discipline::from_guid(*discipline_id);
                Signal::DisciplineChanged {
                    player_id: *entity_id,
                    discipline_id: *discipline_id,
                    discipline: known.map(|d| d.name().to_string()),
                    class: known.map(|d| d.class().name().to_string()),
                }
            }
            GameSignal::BossEncounterDetected {
                definition_id,
                boss_name,
                npc_id,
                ..
            } => Signal::BossDetected {
                boss_id: definition_id.clone(),
                boss_name: boss_name.clone(),
                npc_id: *npc_id,
            },
            GameSignal::BossHpChanged {
                entity_id,
                npc_id,
                entity_name,
                current_hp,
                max_hp,
                old_hp_percent,
                new_hp_percent,
                ..
            } => {
                let percent = whole_percent(*new_hp_percent);
                if percent == whole_percent(*old_hp_percent) {
                    return None;
                }
                Signal::BossHpChanged {
                    entity_id: *entity_id,
                    npc_id: *npc_id,
                    name: entity_name.clone(),
                    percent,
                    hp: *current_hp,
                    max_hp: *max_hp,
                }
            }
            GameSignal::PhaseChanged {
                boss_id,
                old_phase,
                new_phase,
                ..
            } => Signal::PhaseChanged {
                boss_id: boss_id.clone(),
                from: old_phase.clone(),
                to: new_phase.clone(),
            },
            GameSignal::PhaseEndTriggered { phase_id, .. } => Signal::PhaseEnded {
                phase: phase_id.clone(),
            },
            GameSignal::CounterChanged {
                counter_id,
                old_value,
                new_value,
                ..
            } => Signal::CounterChanged {
                counter: counter_id.clone(),
                from: *old_value,
                to: *new_value,
            },
            GameSignal::EntityDeath {
                entity_id,
                entity_type,
                npc_id,
                entity_name,
                killer_id,
                ..
            } => Signal::EntityDeath {
                entity_id: *entity_id,
                name: entity_name.clone(),
                kind: (*entity_type).into(),
                npc_id: nonzero(*npc_id),
                killer_id: nonzero(*killer_id),
            },
            GameSignal::EntityRevived {
                entity_id,
                entity_type,
                npc_id,
                ..
            } => Signal::EntityRevived {
                entity_id: *entity_id,
                kind: (*entity_type).into(),
                npc_id: nonzero(*npc_id),
            },
            _ => return None,
        };
        Some(SignalMessage { signal, t, pull: None })
    }
}
