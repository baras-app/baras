use std::collections::BTreeMap;

use baras_types::ChallengeColumns;
use baras_types::history::{PullDeath, PullEnd, PullProgress};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use super::challenges::ChallengeValue;
use super::challenges::occurrence_summary::{ChallengeOccurrenceSummary, player_summaries, rate};
use super::metrics::PlayerMetrics;
use super::{CombatEncounter, PhaseType, PvpOutcome};
use crate::dsl::{ChallengeDefinition, ChallengeMetric};
use crate::game_time::GameTime;
use crate::intern::resolve;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeSummary {
    /// Of its definition
    pub id: String,
    pub name: String,
    pub metric: ChallengeMetric,
    pub total_value: i64,
    pub event_count: u32,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
    pub columns: ChallengeColumns,
    /// None = use overlay default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    /// Per-occurrence challenges only
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<ChallengeOccurrenceSummary>,
    pub personal_best: bool,
}

impl ChallengeSummary {
    /// A window still open is cut off at `now`
    pub(super) fn of(
        encounter: &CombatEncounter,
        def: &ChallengeDefinition,
        val: ChallengeValue,
        now: Option<NaiveDateTime>,
    ) -> Self {
        let name_of = |entity_id: i64| {
            encounter
                .roster
                .players
                .get(&entity_id)
                .map(|p| resolve(p.name).to_string())
                .unwrap_or_else(|| format!("Player {}", entity_id))
        };
        let duration_secs = val.duration_secs.max(1.0);
        Self {
            metric: def.metric,
            personal_best: def.personal_best,
            total_value: val.value,
            event_count: val.event_count,
            duration_secs,
            per_second: rate(val.value, duration_secs),
            by_player: player_summaries(&val.by_player, val.value, duration_secs, name_of),
            occurrences: val
                .occurrences
                .iter()
                .map(|o| ChallengeOccurrenceSummary::new(o, now, name_of))
                .collect(),
            columns: val.columns,
            color: val.color,
            id: val.id,
            name: val.name,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengePlayerSummary {
    pub entity_id: i64,
    pub name: String,
    pub value: i64,
    pub percent: f32,
    pub per_second: Option<f32>,
}

/// A fight that is over: its numbers, and what identifies it
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FinishedFight {
    pub encounter_id: u64,
    /// e.g. "Brontes - 3"
    #[serde(rename = "display_name")]
    pub name: String,
    #[serde(rename = "encounter_type")]
    pub kind: PhaseType,
    /// Its JSON has whole seconds, as all times here
    #[serde(rename = "start_time", with = "iso_seconds")]
    pub started_at: GameTime,
    /// None when the log stops before the fight does
    #[serde(rename = "end_time", with = "iso_seconds::option")]
    pub ended_at: Option<GameTime>,
    pub duration_seconds: i64,
    /// Same span to the millisecond
    pub duration_ms: i64,
    pub success: bool,
    /// Inferred from faction deaths (None for non-arena encounters)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_outcome: Option<PvpOutcome>,
    /// 8-player warzone matches (metric overlays hide totals)
    pub is_warzone: bool,
    pub pvp_match_end: bool,
    /// PvP only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_score: Option<super::PvpScore>,
    /// Rate = encounter-wide DTPS here
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incoming_damage: Vec<super::metrics::IncomingDamageRow>,
    pub area_name: String,
    /// 0 when unknown
    pub area_id: i64,
    /// e.g. `he3000`
    pub server: String,
    /// In the game's language, unlike the id
    #[serde(rename = "difficulty")]
    pub difficulty_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty_id: Option<i64>,
    pub boss_name: Option<String>,
    /// Definition id; None without one (trash, world bosses)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_id: Option<String>,
    /// As the fight closed; one that never changed is absent
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    #[serde(rename = "player_metrics")]
    pub players: Vec<PlayerMetrics>,
    /// The first one in another area or instance than the fight before it
    #[serde(rename = "is_phase_start")]
    pub starts_section: bool,
    /// None in the open world. The section's time in the instance counts from it
    #[serde(with = "iso_seconds::option")]
    pub instance_entered: Option<GameTime>,
    pub npc_names: Vec<String>,

    // ─── Line numbers in the log ─────────────────────────────────────────────
    pub area_entered_line: Option<u64>,
    /// After the previous encounter ended
    pub event_start_line: Option<u64>,
    /// Includes grace period
    pub event_end_line: Option<u64>,

    // ─── Challenge Results ────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeSummary>,

    /// Dummy parses only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dummy_hp: Option<i64>,

    // ─── How far it got ──────────────────────────────────────────────────────
    /// None for PvP, dummies and unknown bosses
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<PullProgress>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<PullDeath>,
    pub raid_size: u8,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,
    pub end_reason: PullEnd,
    /// Combat never exited before the log ended (truncated / still writing)
    pub partial: bool,
}

mod iso_seconds {
    use chrono::NaiveDateTime;
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::game_time::GameTime;

    pub fn serialize<S: Serializer>(at: &GameTime, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&at.iso())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<GameTime, D::Error> {
        NaiveDateTime::deserialize(from).map(GameTime::from_log)
    }

    pub mod option {
        use serde::Serialize;

        use super::*;

        pub fn serialize<S: Serializer>(at: &Option<GameTime>, to: S) -> Result<S::Ok, S::Error> {
            at.map(GameTime::iso).serialize(to)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<GameTime>, D::Error> {
            Ok(Option::<NaiveDateTime>::deserialize(from)?.map(GameTime::from_log))
        }
    }
}
