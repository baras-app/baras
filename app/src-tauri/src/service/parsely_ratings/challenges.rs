//! Parsely challenge percentiles (`/api/rating/challenge/{slug}`): one table per
//! challenge, whatever the difficulty or group size. Per-occurrence challenges
//! rate each window on `{slug}` ("Individual") and the total on `{slug}-total`.

use std::collections::HashMap;

use baras_core::dsl::ChallengeMetric;
use baras_core::encounter::summary::{ChallengePlayerSummary, ChallengeSummary, FinishedFight};
use baras_core::game_data::Discipline;
use baras_types::{ChallengeRating, ChallengeRatings};

use super::tables::is_live;
use super::{RatingTable, Thresholds, disc_slug, percentile, rating_key};

/// Only finished kills on the live patch are rated, like boss percentiles
pub(super) fn is_rated(fight: &FinishedFight) -> bool {
    fight.success && !fight.partial && is_live(fight)
}

/// Damage on DPS, healing on effective HPS; None for metrics Parsely doesn't rate
fn thresholds(table: &RatingTable, metric: ChallengeMetric) -> Option<&Thresholds> {
    match metric {
        ChallengeMetric::Damage | ChallengeMetric::DamageAbsorbed => Some(&table.dps),
        ChallengeMetric::Healing => Some(&table.ehps),
        _ => None,
    }
}

/// Players without a known discipline or a value are left out
fn rate_players(
    table: &RatingTable,
    t: &Thresholds,
    players: &[ChallengePlayerSummary],
    disciplines: &HashMap<String, Discipline>,
) -> HashMap<String, ChallengeRating> {
    players
        .iter()
        .filter_map(|p| {
            let slug = disc_slug(*disciplines.get(&p.name)?);
            let pct = percentile(t, &slug, p.per_second?);
            let count = rating_key(t, &slug).map_or(0, |key| table.meta.count(key));
            (pct > 0).then(|| (p.name.clone(), ChallengeRating { pct, count }))
        })
        .collect()
}

/// A missing table leaves its part unrated
pub(super) fn rate_challenge(
    c: &ChallengeSummary,
    disciplines: &HashMap<String, Discipline>,
    single: Option<&RatingTable>,
    total: Option<&RatingTable>,
) -> ChallengeRatings {
    let rate = |table: Option<&RatingTable>, players: &[ChallengePlayerSummary]| {
        table
            .and_then(|tb| Some((tb, thresholds(tb, c.metric)?)))
            .map(|(tb, t)| rate_players(tb, t, players, disciplines))
            .unwrap_or_default()
    };
    let source = single.or(total).map(RatingTable::source).unwrap_or_default();
    if c.occurrences.is_empty() {
        return ChallengeRatings {
            total: rate(single, &c.by_player),
            windows: Vec::new(),
            source,
        };
    }
    ChallengeRatings {
        total: rate(total, &c.by_player),
        windows: c.occurrences.iter().map(|o| rate(single, &o.by_player)).collect(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use baras_core::context::GameTime;

    use baras_core::encounter::challenges::occurrence_summary::ChallengeOccurrenceSummary;
    use baras_core::encounter::summary::{ChallengePlayerSummary, ChallengeSummary, FinishedFight};
    use baras_core::game_data::Discipline;

    use super::super::RatingTable;
    use super::super::tables::rated_challenge;
    use super::*;
    use crate::state::MutexExt;

    const DARKNESS: &str = "darkness,kinetic-combat";

    /// Thresholds 100, 90, … 10 for Darkness: a value of 95 is the 90th percentile
    fn table() -> RatingTable {
        let steps: Vec<f32> = (1..=10).rev().map(|i| i as f32 * 10.0).collect();
        let mut t = RatingTable::default();
        t.dps.insert(DARKNESS.into(), steps.clone());
        t.ehps.insert(DARKNESS.into(), steps);
        t
    }

    fn player(name: &str, per_second: Option<f32>) -> ChallengePlayerSummary {
        ChallengePlayerSummary {
            entity_id: 0,
            name: name.into(),
            value: 0,
            percent: 0.0,
            per_second,
        }
    }

    fn challenge(metric: ChallengeMetric, by_player: Vec<ChallengePlayerSummary>, windows: usize) -> ChallengeSummary {
        ChallengeSummary {
            id: "pursuit_droid".into(),
            name: "Pursuit Droid DPS".into(),
            metric,
            total_value: 0,
            event_count: 0,
            duration_secs: 0.0,
            per_second: None,
            occurrences: (0..windows)
                .map(|_| ChallengeOccurrenceSummary {
                    duration_secs: 0.0,
                    total_value: 0,
                    per_second: None,
                    by_player: by_player.clone(),
                })
                .collect(),
            by_player,
            columns: Default::default(),
            color: None,
            personal_best: true,
        }
    }

    fn darkness(names: &[&str]) -> HashMap<String, Discipline> {
        names.iter().map(|n| (n.to_string(), Discipline::Darkness)).collect()
    }

    #[test]
    fn rates_damage_per_second_by_discipline() {
        let c = challenge(ChallengeMetric::Damage, vec![player("Tank", Some(95.0))], 0);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&table()), None);
        assert_eq!(r.total.get("Tank").map(|p| p.pct), Some(90));
        assert!(r.windows.is_empty());
    }

    #[test]
    fn count_and_source_come_from_the_table() {
        let mut t = table();
        t.meta.updated_at = "2026-12-13T06:03:50+00:00".into();
        t.meta.counts.disciplines.insert("darkness".into(), 40);
        t.meta.counts.disciplines.insert("kinetic-combat".into(), 2);
        let c = challenge(ChallengeMetric::Damage, vec![player("Tank", Some(95.0))], 0);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&t), None);
        assert_eq!(r.total.get("Tank").map(|p| p.count), Some(42));
        assert_eq!(r.source.updated, "2026-12-13");
    }

    #[test]
    fn healing_uses_ehps() {
        let mut t = table();
        t.dps.clear();
        let c = challenge(ChallengeMetric::Healing, vec![player("Tank", Some(95.0))], 0);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&t), None);
        assert_eq!(r.total.get("Tank").map(|p| p.pct), Some(90));
    }

    #[test]
    fn unknown_discipline_and_zero_value_are_unrated() {
        let c = challenge(
            ChallengeMetric::Damage,
            vec![
                player("Nobody", Some(95.0)),
                player("Idle", Some(0.0)),
                player("NoRate", None),
            ],
            0,
        );
        let r = rate_challenge(&c, &darkness(&["Idle", "NoRate"]), Some(&table()), None);
        assert!(r.total.is_empty());
    }

    #[test]
    fn other_metrics_are_unrated() {
        let c = challenge(ChallengeMetric::EffectCount, vec![player("Tank", Some(95.0))], 0);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&table()), None);
        assert!(r.total.is_empty());
    }

    #[test]
    fn missing_total_table_rates_windows_only() {
        let c = challenge(ChallengeMetric::Damage, vec![player("Tank", Some(95.0))], 2);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&table()), None);
        assert!(r.total.is_empty());
        assert_eq!(r.windows.len(), 2);
        assert_eq!(r.windows[1].get("Tank").map(|p| p.pct), Some(90));
    }

    #[test]
    fn per_occurrence_total_uses_total_table() {
        let mut total = table();
        // Totals ranked on a table five times higher (500 … 50): 95 is the 10th percentile there
        for v in total.dps.values_mut() {
            v.iter_mut().for_each(|x| *x *= 5.0);
        }
        let c = challenge(ChallengeMetric::Damage, vec![player("Tank", Some(95.0))], 1);
        let r = rate_challenge(&c, &darkness(&["Tank"]), Some(&table()), Some(&total));
        assert_eq!(r.total.get("Tank").map(|p| p.pct), Some(10));
        assert_eq!(r.windows[0].get("Tank").map(|p| p.pct), Some(90));
    }

    #[test]
    fn paths_per_challenge() {
        let c = challenge(ChallengeMetric::Damage, vec![], 2);
        let rated = rated_challenge(&c, "pursuit-droid");
        assert_eq!(rated.single, "challenge/pursuit-droid");
        assert_eq!(rated.total.as_deref(), Some("challenge/pursuit-droid-total"));
        let single = challenge(ChallengeMetric::Damage, vec![], 0);
        assert_eq!(rated_challenge(&single, "pursuit-droid").total, None);
    }

    #[test]
    fn missing_table_needs_download_until_rejected() {
        let cache = super::super::RatingsCache::default();
        let path = "challenge/test-no-such-challenge";
        assert!(cache.needs_download(path));
        cache.state.locked().rejected.insert(path.to_string());
        assert!(!cache.needs_download(path));
    }

    fn at(time: &str) -> GameTime {
        GameTime::from_log(time.parse().unwrap())
    }

    #[test]
    fn wipe_is_not_rated() {
        let kill = FinishedFight {
            success: true,
            started_at: at("9999-01-01T00:00:00"),
            ..Default::default()
        };
        assert!(is_rated(&kill));
        assert!(!is_rated(&FinishedFight::default()));
        let old_patch = FinishedFight {
            started_at: at("2000-01-01T00:00:00"),
            ..kill.clone()
        };
        assert!(!is_rated(&old_patch));
        assert!(!is_rated(&FinishedFight { partial: true, ..kill }));
    }
}
