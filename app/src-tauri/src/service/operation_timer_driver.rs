use super::operation_timer::{Now, OperationTimerState};
use baras_engine::dsl::LoadedBoss;
use baras_engine::{Engine, GameSignal};
use baras_types::InstanceKind;
use chrono::NaiveDateTime;

#[derive(Debug, PartialEq)]
pub(super) enum Transition {
    AreaKindChanged {
        prev: InstanceKind,
        new: InstanceKind,
        area_id: i64,
        difficulty_id: i64,
        name: String,
    },
    AutoStart,
    FinalKill {
        kind: InstanceKind,
        ended_at: NaiveDateTime,
    },
    InstanceReset {
        kind: InstanceKind,
        run_started: Option<NaiveDateTime>,
    },
}

impl OperationTimerState {
    pub(super) fn apply(&mut self, transition: Transition, now: Now) -> bool {
        match transition {
            Transition::AreaKindChanged {
                prev,
                new,
                area_id,
                difficulty_id,
                name,
            } => self.on_area_kind_changed(prev, new, area_id, difficulty_id, name, now),
            Transition::AutoStart => self.auto_start(now),
            Transition::FinalKill { kind, ended_at } => self.on_final_kill(kind, ended_at, now),
            Transition::InstanceReset { kind, run_started } => self.on_instance_reset(kind, run_started, now),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct OperationTimerDriver {
    /// (encounter id, area kind), snapshotted on detection: a fight whose end only comes with a zone-out
    /// ends after the area changed. Only that encounter's kill stops the clock, never a trash pull after a wipe.
    final_boss: Option<(u64, InstanceKind)>,
}

impl OperationTimerDriver {
    /// Only these need the area kind
    pub(super) fn wants(signal: &GameSignal) -> bool {
        matches!(
            signal,
            GameSignal::AreaEntered { .. }
                | GameSignal::BossEncounterDetected { .. }
                | GameSignal::CombatEnded { .. }
                | GameSignal::OperationTimerStart { .. }
                | GameSignal::InstanceReset { .. }
        )
    }

    /// `fight` is the one going on at the signal, `prev` and `kind` are the area kinds before and after it. Historical sessions never drive the clock.
    pub(super) fn forward(
        &mut self,
        signal: &GameSignal,
        engine: &Engine,
        fight: u64,
        prev: InstanceKind,
        kind: InstanceKind,
        live: bool,
    ) -> Option<Transition> {
        let transition = match signal {
            GameSignal::AreaEntered {
                area_id,
                area_name,
                difficulty_id,
                ..
            } if prev != kind => Some(Transition::AreaKindChanged {
                prev,
                new: kind,
                area_id: *area_id,
                difficulty_id: *difficulty_id,
                name: area_display_name(engine.bosses(), *area_id, area_name),
            }),
            GameSignal::BossEncounterDetected { definition_id, .. } => {
                self.final_boss = engine
                    .boss_definition(definition_id)
                    .is_some_and(|d| d.is_final_boss)
                    .then_some((fight, kind));
                // Operations without a start region (or one never logged) start on the first pull
                (kind == InstanceKind::Operation).then_some(Transition::AutoStart)
            }
            GameSignal::CombatEnded {
                end_time,
                encounter_id,
                success: true,
                ..
            } => self
                .final_boss
                .take_if(|(id, _)| id == encounter_id)
                .map(|(_, kind)| Transition::FinalKill {
                    kind,
                    ended_at: *end_time,
                }),
            // A `[area.timer_start]` region is explicit opt-in, so no area-kind gate
            GameSignal::OperationTimerStart { .. } => Some(Transition::AutoStart),
            GameSignal::InstanceReset { run_started, .. } => Some(Transition::InstanceReset {
                kind,
                run_started: *run_started,
            }),
            _ => None,
        };
        transition.filter(|_| live)
    }
}

/// The fight at the first of `signals`: the one they end, else `current`, the one after them
pub(super) fn detected_in(signals: &[GameSignal], current: u64) -> u64 {
    signals
        .iter()
        .find_map(|signal| match signal {
            GameSignal::CombatEnded { encounter_id, .. } => Some(*encounter_id),
            _ => None,
        })
        .unwrap_or(current)
}

/// From the loaded definitions (the parser loads them before dispatching AreaEntered), else as
/// logged. PvP areas all show as "PvP".
fn area_display_name(bosses: &[LoadedBoss], area_id: i64, logged: &str) -> String {
    if baras_engine::game_data::is_pvp_area(area_id) {
        return "PvP".to_string();
    }
    bosses
        .iter()
        .find(|d| d.area_id == area_id)
        .filter(|d| !d.area_name.is_empty())
        .map_or_else(|| logged.to_string(), |d| d.area_name.clone())
}

#[cfg(test)]
#[path = "operation_timer_replay_tests.rs"]
mod replay_tests;
