//! Trash fights: the non-boss combats inside an instance, kept small so a
//! run's recap can total what each player did between boss pulls.

use serde::{Deserialize, Serialize};

use baras_types::history::Totals;

use crate::encounter::summary::EncounterSummary;
use crate::encounter::{PhaseType, metrics::PlayerMetrics};
use crate::history::is_recordable;
use crate::history::time::start_ms_of;

/// Safety valve on one log's trash records; the first ones are kept
pub(super) const MAX_TRASH: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashRecord {
    /// Combat start, the same clock as `PullRecord::start_ms`
    pub start_ms: i64,
    pub duration_secs: i64,
    pub area_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub difficulty: String,
    pub roster: Vec<TrashLine>,
    /// Player names in death order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashLine {
    pub name: String,
    pub totals: Totals,
}

pub(super) fn totals_of(m: &PlayerMetrics) -> Totals {
    Totals {
        damage: m.total_damage,
        healing: m.total_healing_effective,
        healing_raw: m.total_healing,
        taken: m.total_damage_taken,
        received: m.total_healing_received_effective,
        received_raw: m.total_healing_received,
        shielding: m.total_shielding,
    }
}

/// Instanced non-boss fights with any damage dealt or taken, capped at
/// `MAX_TRASH`. Open world, PvP and dummies are never kept.
pub(super) fn trash_records(summaries: &[EncounterSummary]) -> Vec<TrashRecord> {
    summaries
        .iter()
        .filter(|s| !is_recordable(s) && s.instance_entered.is_some())
        .filter(|s| !matches!(s.encounter_type, PhaseType::PvP | PhaseType::DummyParse))
        .filter(|s| {
            s.player_metrics
                .iter()
                .any(|m| m.total_damage > 0 || m.total_damage_taken > 0)
        })
        .filter_map(|s| {
            Some(TrashRecord {
                start_ms: start_ms_of(s.start_time.as_deref()?)?,
                duration_secs: s.duration_seconds,
                area_id: s.area_id,
                difficulty: s.difficulty.clone().unwrap_or_default(),
                roster: s
                    .player_metrics
                    .iter()
                    .map(|m| TrashLine {
                        name: m.name.clone(),
                        totals: totals_of(m),
                    })
                    .collect(),
                deaths: s.deaths.iter().map(|d| d.name.clone()).collect(),
            })
        })
        .take(MAX_TRASH)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fight(start: &str, damage: i64) -> EncounterSummary {
        EncounterSummary {
            start_time: Some(start.to_string()),
            instance_entered: Some("2026-11-27T20:00:00".into()),
            encounter_type: PhaseType::Raid,
            player_metrics: vec![PlayerMetrics {
                total_damage: damage,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn keeps_only_instanced_trash() {
        let boss = EncounterSummary {
            boss_name: Some("Boss".into()),
            ..fight("2026-11-27T20:01:00", 10)
        };
        let open_world = EncounterSummary {
            instance_entered: None,
            ..fight("2026-11-27T20:02:00", 10)
        };
        let idle = fight("2026-11-27T20:03:00", 0);
        let pvp = EncounterSummary {
            encounter_type: PhaseType::PvP,
            ..fight("2026-11-27T20:04:00", 10)
        };
        let trash = fight("2026-11-27T20:05:00", 100);
        let out = trash_records(&[boss, open_world, idle, pvp, trash]);
        let starts: Vec<i64> = out.iter().map(|t| t.start_ms).collect();
        assert_eq!(starts, [start_ms_of("2026-11-27T20:05:00").unwrap()]);
    }
}
