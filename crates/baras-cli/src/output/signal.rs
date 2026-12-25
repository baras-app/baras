use std::collections::HashMap;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use baras_engine::log::EntityKind;
use baras_engine::{Signal, resolve};
use baras_types::Discipline;

/// One line of signals.ndjson
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalMessage {
    #[serde(flatten)]
    pub signal: SignalRecord,
    pub t: NaiveDateTime,
    /// `fight_id` of the fight it belongs to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedKind {
    Player,
    Npc,
    Companion,
    Unknown,
}

impl From<EntityKind> for RecordedKind {
    fn from(t: EntityKind) -> Self {
        match t {
            EntityKind::Player => Self::Player,
            EntityKind::Npc => Self::Npc,
            EntityKind::Companion => Self::Companion,
            EntityKind::Empty | EntityKind::SelfReference => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SignalRecord {
    CombatStarted {
        fight_id: u64,
    },
    CombatEnded {
        fight_id: u64,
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
        kind: RecordedKind,
        /// NPC type; None for players
        npc_id: Option<i64>,
        /// None when the death was read off 0 HP
        killer_id: Option<i64>,
    },
    EntityRevived {
        entity_id: i64,
        kind: RecordedKind,
        npc_id: Option<i64>,
    },
}

impl SignalRecord {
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

/// The engine repeats the local player and every discipline at each fight; only changes are passed on.
#[derive(Debug, Default)]
pub struct SignalConverter {
    local_player: Option<i64>,
    disciplines: HashMap<i64, i64>,
}

impl SignalConverter {
    /// None for signals that are not public and for repeats
    pub fn convert(&mut self, signal: &Signal) -> Option<SignalMessage> {
        let mut t = signal.timestamp();
        let signal = match signal {
            Signal::CombatStarted { fight_id, .. } => SignalRecord::CombatStarted { fight_id: *fight_id },
            Signal::CombatEnded {
                end_time,
                fight_id,
                success,
                ..
            } => {
                t = *end_time;
                SignalRecord::CombatEnded {
                    fight_id: *fight_id,
                    success: *success,
                }
            }
            Signal::AreaEntered {
                area_id,
                area_name,
                difficulty_id,
                difficulty_name,
                ..
            } => SignalRecord::AreaEntered {
                area_id: *area_id,
                area_name: area_name.clone(),
                difficulty_id: nonzero(*difficulty_id),
                difficulty: Some(difficulty_name.clone()).filter(|name| !name.is_empty()),
            },
            Signal::InstanceReset { run_started, .. } => SignalRecord::InstanceReset {
                run_started: *run_started,
            },
            Signal::PlayerInitialized { entity_id, name, .. } => {
                if self.local_player.replace(*entity_id) == Some(*entity_id) {
                    return None;
                }
                SignalRecord::LocalPlayer {
                    id: *entity_id,
                    name: resolve(*name).to_string(),
                }
            }
            Signal::DisciplineChanged {
                entity_id,
                discipline_id,
                ..
            } => {
                if self.disciplines.insert(*entity_id, *discipline_id) == Some(*discipline_id) {
                    return None;
                }
                let known = Discipline::from_guid(*discipline_id);
                SignalRecord::DisciplineChanged {
                    player_id: *entity_id,
                    discipline_id: *discipline_id,
                    discipline: known.map(|d| d.name().to_string()),
                    class: known.map(|d| d.class().name().to_string()),
                }
            }
            Signal::BossEncounterDetected {
                definition_id,
                boss_name,
                npc_id,
                ..
            } => SignalRecord::BossDetected {
                boss_id: definition_id.clone(),
                boss_name: boss_name.clone(),
                npc_id: *npc_id,
            },
            Signal::BossHpChanged {
                entity,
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
                SignalRecord::BossHpChanged {
                    entity_id: entity.id,
                    npc_id: entity.npc_id,
                    name: entity.name().to_string(),
                    percent,
                    hp: *current_hp,
                    max_hp: *max_hp,
                }
            }
            Signal::PhaseChanged {
                boss_id,
                old_phase,
                new_phase,
                ..
            } => SignalRecord::PhaseChanged {
                boss_id: boss_id.clone(),
                from: old_phase.clone(),
                to: new_phase.clone(),
            },
            Signal::PhaseEndTriggered { phase_id, .. } => SignalRecord::PhaseEnded {
                phase: phase_id.clone(),
            },
            Signal::CounterChanged {
                counter_id,
                old_value,
                new_value,
                ..
            } => SignalRecord::CounterChanged {
                counter: counter_id.clone(),
                from: *old_value,
                to: *new_value,
            },
            Signal::EntityDeath { entity, killer_id, .. } => SignalRecord::EntityDeath {
                entity_id: entity.id,
                name: entity.name().to_string(),
                kind: entity.entity_type.into(),
                npc_id: nonzero(entity.npc_id),
                killer_id: nonzero(*killer_id),
            },
            Signal::EntityRevived { entity, .. } => SignalRecord::EntityRevived {
                entity_id: entity.id,
                kind: entity.entity_type.into(),
                npc_id: nonzero(entity.npc_id),
            },
            _ => return None,
        };
        Some(SignalMessage {
            signal,
            t,
            fight_id: None,
        })
    }
}
