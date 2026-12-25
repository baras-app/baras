//! Files the releases from 2026-09-29 to 2026-11-05 wrote, before `PullRecord` and its version number. A log that is
//! gone can't be scanned again, so they stay readable.

use std::path::PathBuf;

use baras_types::history::FightEnd;
use chrono::NaiveDateTime;
use serde::Deserialize;

use super::{ChallengeLine, LogHistory, PullRecord, RosterLine};
use crate::history::time::start_ms_of;
use baras_engine::fight::FightKind;
use baras_engine::fight::metrics::PlayerMetrics;

#[derive(Deserialize)]
pub(super) struct LegacyLogHistory {
    filename: String,
    #[serde(default)]
    path: Option<PathBuf>,
    character_name: Option<String>,
    started_at: Option<NaiveDateTime>,
    pulls: Vec<LegacyPull>,
}

#[derive(Deserialize)]
struct LegacyPull {
    encounter_id: u64,
    display_name: String,
    #[serde(deserialize_with = "super::stored_kind::deserialize")]
    encounter_type: FightKind,
    start_time: Option<String>,
    end_time: Option<String>,
    duration_seconds: i64,
    success: bool,
    area_name: String,
    difficulty: Option<String>,
    boss_name: Option<String>,
    player_metrics: Vec<PlayerMetrics>,
    #[serde(default)]
    challenges: Vec<LegacyChallenge>,
    parsely_link: Option<String>,
}

#[derive(Deserialize)]
struct LegacyChallenge {
    name: String,
    metric: String,
    total_value: i64,
    duration_secs: f32,
    per_second: Option<f32>,
    by_player: Vec<LegacyChallengePlayer>,
}

#[derive(Deserialize)]
struct LegacyChallengePlayer {
    entity_id: i64,
    value: i64,
}

impl LegacyLogHistory {
    /// With the Parsely links, which are kept elsewhere now. Version 0, so that the index marks it stale
    pub fn convert(self) -> (LogHistory, Vec<(i64, String)>) {
        let mut links = Vec::new();
        let mut pulls = Vec::with_capacity(self.pulls.len());
        for mut pull in self.pulls {
            let link = pull.parsely_link.take();
            let record = PullRecord::from(pull);
            links.extend(link.map(|link| (record.start_ms, link)));
            pulls.push(record);
        }
        let history = LogHistory {
            version: 0,
            filename: self.filename,
            path: self.path,
            character_name: self.character_name,
            player: None,
            started_at: self.started_at,
            source_len: 0,
            source_mtime: 0,
            pulls,
            trash: Vec::new(),
            timer_starts: Vec::new(),
            visits: Vec::new(),
            continuity: Default::default(),
            areas: Vec::new(),
        };
        (history, links)
    }
}

impl From<LegacyPull> for PullRecord {
    fn from(p: LegacyPull) -> Self {
        let start_time = p.start_time.unwrap_or_default();
        Self {
            start_ms: start_ms_of(&start_time)
                .or_else(|| p.end_time.as_deref().and_then(start_ms_of))
                .unwrap_or(p.encounter_id as i64),
            encounter_id: p.encounter_id,
            start_time,
            end_time: p.end_time,
            duration_secs: p.duration_seconds,
            kind: p.encounter_type,
            area_name: p.area_name,
            difficulty: p.difficulty,
            boss_name: p.boss_name,
            display_name: p.display_name,
            success: p.success,
            // How a fight ended was not kept, only whether it was won
            end_reason: if p.success { FightEnd::Kill } else { FightEnd::Unknown },
            roster: p.player_metrics.iter().map(RosterLine::from).collect(),
            challenges: p.challenges.into_iter().map(ChallengeLine::from).collect(),
            ..Default::default()
        }
    }
}

impl From<LegacyChallenge> for ChallengeLine {
    fn from(c: LegacyChallenge) -> Self {
        Self {
            name: c.name,
            metric: c.metric,
            total_value: c.total_value,
            per_second: c.per_second,
            by_player: c.by_player.iter().map(|p| (p.entity_id, p.value)).collect(),
            duration_secs: c.duration_secs,
            occurrences: Vec::new(),
            personal_best: true,
        }
    }
}
