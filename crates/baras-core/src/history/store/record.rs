//! `PullRecord` is the subset of `FinishedFight` the History tab needs. It is on players' disks: `FinishedFight` can
//! change without a store version bump, this can not.

use serde::{Deserialize, Serialize};

use baras_types::history::{FightDeath, FightEnd, FightProgress, Totals};
use baras_types::{Discipline, PvpFaction};

use super::ChallengeLine;
use crate::history::time::start_ms;
use baras_engine::GameTime;
use baras_engine::fight::metrics::PlayerMetrics;
use baras_engine::fight::summary::FinishedFight;
use baras_engine::fight::{FightKind, PvpOutcome};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PullRecord {
    /// Stable key within the log: combat start as Unix ms, taking local timestamps at face value. Survives
    /// re-parses and definition changes, unlike `encounter_id`.
    pub start_ms: i64,
    pub encounter_id: u64,
    pub start_time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    pub duration_secs: i64,
    #[serde(with = "super::stored_kind")]
    pub kind: FightKind,
    pub area_name: String,
    #[serde(default)]
    pub area_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_name: Option<String>,
    pub display_name: String,
    pub success: bool,
    #[serde(default)]
    pub end_reason: FightEnd,
    #[serde(default)]
    pub partial: bool,
    pub raid_size: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<FightProgress>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<FightDeath>,
    pub roster: Vec<RosterLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_outcome: Option<PvpOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_score: Option<baras_engine::fight::PvpScore>,
    #[serde(default)]
    pub is_warzone: bool,
    #[serde(default, skip_serializing_if = "baras_types::serde_defaults::is_false")]
    pub pvp_match_end: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dummy_hp: Option<i64>,
}

#[derive(Default)]
pub struct SpecLabels {
    pub discipline: Option<String>,
    pub role: Option<String>,
    pub role_icon: Option<String>,
    pub discipline_icon: Option<String>,
}

impl RosterLine {
    pub(crate) fn spec_labels(&self) -> SpecLabels {
        let d = self.discipline;
        SpecLabels {
            discipline: self.discipline_name.clone(),
            role: d.map(|d| format!("{:?}", d.role())),
            role_icon: d.map(|d| d.role().icon_name().to_string()),
            discipline_icon: d.map(|d| d.icon_name().to_string()),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RosterLine {
    pub entity_id: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline: Option<Discipline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    pub dps: i64,
    pub edps: i64,
    pub bossdps: i64,
    pub hps: i64,
    pub ehps: i64,
    pub dtps: i64,
    pub apm: f32,
    #[serde(default)]
    pub crit_pct: f32,
    #[serde(default)]
    pub crit_damage_pct: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_faction: Option<PvpFaction>,
    /// Whole-pull totals (zero in history before version 9)
    #[serde(default)]
    pub totals: Totals,
}

impl From<&PlayerMetrics> for RosterLine {
    fn from(m: &PlayerMetrics) -> Self {
        Self {
            entity_id: m.entity_id,
            name: m.name.clone(),
            discipline: m.discipline,
            discipline_name: m.discipline_name.clone(),
            item_rating: m.item_rating,
            dps: m.dps,
            edps: m.edps,
            bossdps: m.bossdps,
            hps: m.hps,
            ehps: m.ehps,
            dtps: m.dtps,
            apm: m.apm,
            crit_pct: m.damage_crit_pct,
            crit_damage_pct: m.crit_damage_pct,
            pvp_faction: m.pvp_faction,
            totals: super::trash::totals_of(m),
        }
    }
}

impl From<&FinishedFight> for PullRecord {
    fn from(f: &FinishedFight) -> Self {
        Self {
            start_ms: start_ms(f),
            encounter_id: f.fight_id,
            start_time: f.started_at.iso(),
            end_time: f.ended_at.map(GameTime::iso),
            duration_secs: f.duration_seconds,
            kind: f.kind,
            area_name: f.area_name.clone(),
            area_id: f.area_id,
            server: f.server.clone(),
            difficulty: f.difficulty_name.clone(),
            boss_name: f.boss_name.clone(),
            display_name: f.name.clone(),
            success: f.success,
            // Won is a kill, whatever the log ends in
            end_reason: if f.success { FightEnd::Kill } else { f.end_reason },
            partial: f.partial,
            raid_size: f.raid_size,
            progress: f.progress.clone(),
            deaths: f.deaths.clone(),
            roster: f.players.iter().map(RosterLine::from).collect(),
            challenges: f.challenges.iter().map(ChallengeLine::from).collect(),
            pvp_outcome: f.pvp_outcome,
            pvp_score: f.pvp_score.clone(),
            is_warzone: f.is_warzone,
            pvp_match_end: f.pvp_match_end,
            dummy_hp: f.dummy_hp,
        }
    }
}
