use std::collections::BTreeMap;

use baras_types::history::PullEnd;
use serde::{Deserialize, Serialize};

use super::{ChallengeReport, DeathReport, PlayerReport};
use baras_engine::GameTime;
use baras_engine::encounter::summary::FinishedFight;
use baras_engine::encounter::{PhaseType, PvpOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FightKind {
    Operation,
    Flashpoint,
    Pvp,
    Dummy,
    OpenWorld,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FightResult {
    Kill,
    Wipe,
    /// The boss reset without a wipe
    Reset,
    /// The player left combat with the boss alive
    LeftCombat,
    /// The log stops mid-fight
    LogEnd,
    /// PvP
    Win,
    /// PvP
    Loss,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseReport {
    pub id: String,
    /// Seconds into the fight
    pub at_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossReport {
    pub npc_id: i64,
    pub name: String,
    /// Last seen, 0-100. A boss that reset is back at 100: `lowest_hp_pct` has how far the fight got
    pub hp_pct: f32,
    pub lowest_hp_pct: f32,
    pub lowest_at_secs: f32,
    pub dead: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FightReport {
    pub encounter_id: u64,
    /// Beside summary.json; None when events were not asked for
    pub parquet_file: Option<String>,
    /// e.g. "Coratanni - 2"
    pub name: String,
    pub kind: FightKind,
    pub boss_id: Option<String>,
    pub boss_name: Option<String>,
    pub difficulty_id: Option<i64>,
    pub difficulty: Option<String>,
    pub area_id: i64,
    pub area_name: String,
    pub server: Option<String>,
    /// Whole seconds
    pub start: Option<String>,
    /// Whole seconds
    pub end: Option<String>,
    pub duration_ms: i64,
    pub result: FightResult,
    /// The log ended before the fight did
    pub partial: bool,
    pub players: Vec<PlayerReport>,
    pub deaths: Vec<DeathReport>,
    /// In the order entered
    pub phases: Vec<PhaseReport>,
    /// The latest one in the boss's own order
    pub furthest_phase: Option<String>,
    pub bosses: Vec<BossReport>,
    pub counters: BTreeMap<String, u32>,
    pub challenges: Vec<ChallengeReport>,
}

impl From<PhaseType> for FightKind {
    fn from(kind: PhaseType) -> Self {
        match kind {
            PhaseType::Raid => Self::Operation,
            PhaseType::Flashpoint => Self::Flashpoint,
            PhaseType::PvP => Self::Pvp,
            PhaseType::DummyParse => Self::Dummy,
            PhaseType::OpenWorld => Self::OpenWorld,
        }
    }
}

impl FightReport {
    pub fn new(fight: &FinishedFight, parquet_file: Option<String>) -> Self {
        let s = fight;
        let fight_secs = s.duration_ms as f32 / 1000.0;
        let progress = s.progress.clone().unwrap_or_default();
        Self {
            encounter_id: s.encounter_id,
            parquet_file,
            name: s.name.clone(),
            kind: s.kind.into(),
            boss_id: s.boss_id.clone(),
            boss_name: s.boss_name.clone(),
            difficulty_id: s.difficulty_id,
            difficulty: s.difficulty_name.clone(),
            area_id: s.area_id,
            area_name: s.area_name.clone(),
            server: Some(s.server.clone()).filter(|server| !server.is_empty()),
            start: Some(s.started_at.iso()),
            end: s.ended_at.map(GameTime::iso),
            duration_ms: s.duration_ms,
            result: result_of(s),
            partial: s.partial || s.end_reason == PullEnd::LogEnd,
            players: s.players.iter().map(PlayerReport::from).collect(),
            // The raid can stay in combat after the kill; dying then is not part of the fight
            deaths: s
                .deaths
                .iter()
                .filter(|d| !s.success || d.secs <= fight_secs)
                .map(|d| DeathReport::new(d, fight_secs))
                .collect(),
            phases: progress
                .phases_seen
                .into_iter()
                .map(|(id, at_secs)| PhaseReport { id, at_secs })
                .collect(),
            furthest_phase: progress.phase_reached.map(|p| p.id),
            bosses: progress
                .bosses
                .into_iter()
                .map(|b| BossReport {
                    npc_id: b.npc_id,
                    name: b.name,
                    hp_pct: b.last_pct,
                    lowest_hp_pct: b.lowest_pct,
                    lowest_at_secs: b.lowest_at_secs,
                    dead: b.dead,
                })
                .collect(),
            counters: s.counters.clone(),
            challenges: s.challenges.iter().map(ChallengeReport::from).collect(),
        }
    }
}

fn result_of(s: &FinishedFight) -> FightResult {
    if s.kind == PhaseType::PvP {
        // An arena round or warzone the log doesn't decide counts as a success internally
        return match s.pvp_outcome {
            Some(PvpOutcome::Win) => FightResult::Win,
            Some(PvpOutcome::Loss) => FightResult::Loss,
            _ => FightResult::Unknown,
        };
    }
    match s.end_reason {
        PullEnd::Kill => FightResult::Kill,
        PullEnd::Wipe => FightResult::Wipe,
        PullEnd::Reset => FightResult::Reset,
        PullEnd::LogEnd => FightResult::LogEnd,
        PullEnd::LeftCombat => FightResult::LeftCombat,
        PullEnd::Loss => FightResult::Loss,
        PullEnd::Unknown => FightResult::Unknown,
    }
}
