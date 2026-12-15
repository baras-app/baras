//! Compare: two pulls side by side over a matching window of each

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::history::PullRow;

use super::{
    AbilityBreakdown, EncounterTimeline, PlayerDeath, RaidOverviewRow, ReplayData, TimeRange, TimeSeriesPoint,
};

/// One side's pull: its log's path and the pull's stable key in that log
/// (`PullRow::start_ms`). Session ordinals differ between parses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareSide {
    pub log: String,
    pub start_ms: i64,
}

impl CompareSide {
    /// None when the pull's log is archived or gone
    pub fn of(row: &PullRow) -> Option<Self> {
        Some(Self {
            log: row.path.clone()?,
            start_ms: row.start_ms,
        })
    }
}

/// The pull being compared and every pull it may be compared with, newest first
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareCandidates {
    pub a: ComparePull,
    pub others: Vec<ComparePull>,
    /// Training dummy parses: one player, no boss, no phases
    #[serde(default)]
    pub is_dummy: bool,
}

/// A pull and where it falls among the boss's pulls of its run, else of its
/// log ("Pull 2 of 5")
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparePull {
    pub row: PullRow,
    pub number: u16,
    pub of: u16,
    /// The raid night (run) it belongs to: equal on pulls of one night
    #[serde(default)]
    pub run: Option<u32>,
}

/// Every row numbered within its own log, by start time
pub fn number_pulls(rows: Vec<PullRow>) -> Vec<ComparePull> {
    let place = |r: &PullRow| {
        let same_log = rows.iter().filter(|o| o.filename == r.filename);
        (
            same_log.clone().filter(|o| o.start_ms <= r.start_ms).count() as u16,
            same_log.count() as u16,
        )
    };
    let places: Vec<(u16, u16)> = rows.iter().map(place).collect();
    rows.into_iter()
        .zip(places)
        .map(|(row, (number, of))| ComparePull {
            row,
            number,
            of,
            run: None,
        })
        .collect()
}

/// Which part of each pull is compared
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CompareCut {
    #[default]
    WholePull,
    /// Both sides end at `secs`, or at the shorter pull's end when that is earlier
    UpTo { secs: f32 },
    /// Each side's own span of this phase's `instance`-th run (from 1)
    Phase {
        phase_id: String,
        instance: i64,
        /// Seconds into each run where both end, if before the shorter run's end
        #[serde(default)]
        up_to: Option<f32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareSideData {
    pub timeline: EncounterTimeline,
    /// None when this side never reached the chosen phase
    pub window: Option<TimeRange>,
    pub players: Vec<RaidOverviewRow>,
    /// Players' summed running totals
    pub lines: CompareLines,
    pub taken_by_ability: Vec<AbilityBreakdown>,
    /// Over the whole pull, not only the window
    pub deaths: Vec<PlayerDeath>,
    /// Off-GCD presses and presses with a 30s+ cooldown, one row per player
    pub cooldowns: Vec<CastRow>,
    /// Casts of the bosses, one row per boss
    pub boss_casts: Vec<CastRow>,
    /// The pull's boss challenges as stored, never cut to the window
    #[serde(default)]
    pub challenges: Vec<CompareChallenge>,
    /// Item rating per player name, logged at the pull's start (8.0+)
    #[serde(default)]
    pub item_ratings: HashMap<String, u16>,
}

/// A boss challenge as stored: the pull's total and each occurrence, per player
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareChallenge {
    pub name: String,
    pub shows: ChallengeShows,
    /// Neither more nor less is better: the change is not colored
    pub neutral: bool,
    pub total: Vec<ChallengeValue>,
    pub occurrences: Vec<Vec<ChallengeValue>>,
}

/// What a challenge's definition shows, as the challenge overlay does; with
/// both, the total leads
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeShows {
    Total,
    PerSecond,
    TotalAndPerSecond,
}

/// One player's value on a challenge: the total, and its rate per second
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeValue {
    pub name: String,
    pub value: f64,
    pub per_second: Option<f64>,
}

/// Running totals over a window, one line per metric with a line: the
/// point's `bucket_start_ms` is its pull time, the first is 0 at the window's
/// start. Effective healing, as in EHPS.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareLines {
    pub damage: Vec<TimeSeriesPoint>,
    pub boss_damage: Vec<TimeSeriesPoint>,
    pub healing: Vec<TimeSeriesPoint>,
    pub healing_taken: Vec<TimeSeriesPoint>,
    pub taken: Vec<TimeSeriesPoint>,
    pub threat: Vec<TimeSeriesPoint>,
}

/// One press on the Timeline tab; `time_secs` is pull time
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastMark {
    pub time_secs: f32,
    pub ability_id: i64,
    pub ability_name: String,
    /// Woven between GCDs; only set for a player's rotation
    #[serde(default)]
    pub off_gcd: bool,
}

/// One player of one pull over its window, for the player view
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparePlayerSide {
    pub lines: CompareLines,
    pub damage_abilities: Vec<AbilityBreakdown>,
    pub healing_abilities: Vec<AbilityBreakdown>,
    pub healing_taken_abilities: Vec<AbilityBreakdown>,
    pub taken_abilities: Vec<AbilityBreakdown>,
    /// Every press, in order
    pub casts: Vec<CastMark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparePlayers {
    pub a: ComparePlayerSide,
    pub b: ComparePlayerSide,
}

/// Where everyone stood over both pulls, for the side-by-side replay
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareReplay {
    pub a: ReplayData,
    pub b: ReplayData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastRow {
    pub name: String,
    pub marks: Vec<CastMark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareData {
    pub a: CompareSideData,
    pub b: CompareSideData,
}

/// The window of each side for a cut. Never extends past that side's
/// duration, so nothing after exit combat is counted.
pub fn compare_windows(
    cut: &CompareCut,
    a: &EncounterTimeline,
    b: &EncounterTimeline,
) -> (Option<TimeRange>, Option<TimeRange>) {
    let (da, db) = (a.duration_secs, b.duration_secs);
    match cut {
        CompareCut::WholePull => (Some(TimeRange::full(da)), Some(TimeRange::full(db))),
        CompareCut::UpTo { secs } => {
            let end = da.min(db).min(*secs).max(0.0);
            (Some(TimeRange::full(end)), Some(TimeRange::full(end)))
        }
        CompareCut::Phase {
            phase_id,
            instance,
            up_to,
        } => {
            let span = |t: &EncounterTimeline| {
                let p = t
                    .phases
                    .iter()
                    .find(|p| &p.phase_id == phase_id && p.instance == *instance)?;
                let end = p
                    .end_secs
                    .min(t.duration_secs)
                    .min(p.start_secs + up_to.unwrap_or(f32::MAX));
                (p.start_secs < end).then(|| TimeRange::new(p.start_secs, end))
            };
            (span(a), span(b))
        }
    }
}

/// How a row's two players were matched
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairedBy {
    Name,
    Discipline,
    Role,
    /// On one side only
    Unpaired,
}

/// Rows of the player table: indexes into `a` and `b`. The same player in the
/// same role first (a healer who came back as DPS is not their own pair), then
/// the same discipline (mirrors as one), then the same role; within a
/// discipline or role the highest `rank` on each side go together.
pub fn pair_players(
    a: &[RaidOverviewRow],
    b: &[RaidOverviewRow],
    rank: impl Fn(&RaidOverviewRow) -> f64,
) -> Vec<(Option<usize>, Option<usize>, PairedBy)> {
    // Players only, best first, so each pass pairs best with best
    let ranked = |rows: &[RaidOverviewRow]| {
        let mut idx: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].entity_type == "Player").collect();
        idx.sort_by(|&x, &y| rank(&rows[y]).total_cmp(&rank(&rows[x])));
        idx
    };
    let (mut left, mut right) = (ranked(a), ranked(b));
    let discipline = |r: &RaidOverviewRow| {
        let name = r.discipline_name.as_deref()?;
        Some(
            crate::history::discipline_mirror(name)
                .map_or(name, |(first, _)| first)
                .to_string(),
        )
    };
    let role = |r: &RaidOverviewRow| r.role_icon.clone();
    let name = |r: &RaidOverviewRow| Some(format!("{}|{}", r.name, r.role_icon.as_deref().unwrap_or_default()));
    let passes: [(&dyn Fn(&RaidOverviewRow) -> Option<String>, PairedBy); 3] = [
        (&name, PairedBy::Name),
        (&discipline, PairedBy::Discipline),
        (&role, PairedBy::Role),
    ];
    let mut out = Vec::new();
    for (key, by) in passes {
        left.retain(|&i| {
            let Some(k) = key(&a[i]) else { return true };
            let Some(pos) = right.iter().position(|&j| key(&b[j]).as_ref() == Some(&k)) else {
                return true;
            };
            out.push((Some(i), Some(right.remove(pos)), by));
            false
        });
    }
    out.extend(left.into_iter().map(|i| (Some(i), None, PairedBy::Unpaired)));
    out.extend(right.into_iter().map(|j| (None, Some(j), PairedBy::Unpaired)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PhaseSegment;

    fn tl(duration: f32, phases: &[(&str, f32, f32)]) -> EncounterTimeline {
        EncounterTimeline {
            duration_secs: duration,
            phases: phases
                .iter()
                .map(|(id, start, end)| PhaseSegment {
                    phase_id: id.to_string(),
                    phase_name: id.to_string(),
                    instance: 1,
                    start_secs: *start,
                    end_secs: *end,
                })
                .collect(),
        }
    }

    #[test]
    fn up_to_cuts_both_at_the_mark_but_never_past_the_shorter_pull() {
        let c = |secs| compare_windows(&CompareCut::UpTo { secs }, &tl(342.0, &[]), &tl(428.0, &[]));
        let (a, b) = c(60.0);
        assert_eq!((a.unwrap().end, b.unwrap().end), (60.0, 60.0));
        assert_eq!(c(900.0).1.unwrap().end, 342.0);
    }

    #[test]
    fn whole_pull_ends_at_each_sides_own_duration() {
        let (a, b) = compare_windows(&CompareCut::WholePull, &tl(342.0, &[]), &tl(428.0, &[]));
        assert_eq!((a.unwrap().end, b.unwrap().end), (342.0, 428.0));
    }

    #[test]
    fn up_to_in_a_phase_cuts_both_runs_the_same_time_in() {
        let a = tl(342.0, &[("kephess", 150.0, 262.0)]);
        let b = tl(428.0, &[("kephess", 138.0, 228.0)]);
        let cut = |up_to| CompareCut::Phase {
            phase_id: "kephess".into(),
            instance: 1,
            up_to: Some(up_to),
        };
        let (wa, wb) = compare_windows(&cut(60.0), &a, &b);
        assert_eq!((wa.unwrap().start, wa.unwrap().end), (150.0, 210.0));
        assert_eq!((wb.unwrap().start, wb.unwrap().end), (138.0, 198.0));
        // Never past a run's own end
        assert_eq!(compare_windows(&cut(500.0), &a, &b).1.unwrap().end, 228.0);
    }

    #[test]
    fn phase_uses_each_sides_own_span() {
        let a = tl(342.0, &[("kephess", 150.0, 262.0)]);
        let b = tl(428.0, &[("kephess", 138.0, 228.0)]);
        let (wa, wb) = compare_windows(
            &CompareCut::Phase {
                phase_id: "kephess".into(),
                instance: 1,
                up_to: None,
            },
            &a,
            &b,
        );
        assert_eq!((wa.unwrap().start, wa.unwrap().end), (150.0, 262.0));
        assert_eq!((wb.unwrap().start, wb.unwrap().end), (138.0, 228.0));
    }

    #[test]
    fn unreached_phase_is_none_for_that_side_only() {
        let a = tl(342.0, &[]);
        let b = tl(428.0, &[("burn", 330.0, 428.0)]);
        let (wa, wb) = compare_windows(
            &CompareCut::Phase {
                phase_id: "burn".into(),
                instance: 1,
                up_to: None,
            },
            &a,
            &b,
        );
        assert!(wa.is_none() && wb.is_some());
    }

    #[test]
    fn phase_picks_the_asked_instance_on_each_side() {
        let mut a = tl(300.0, &[("add", 30.0, 60.0), ("add", 120.0, 150.0)]);
        a.phases[1].instance = 2;
        let b = tl(300.0, &[("add", 40.0, 70.0)]);
        let (wa, wb) = compare_windows(
            &CompareCut::Phase {
                phase_id: "add".into(),
                instance: 2,
                up_to: None,
            },
            &a,
            &b,
        );
        assert_eq!(wa.unwrap().start, 120.0);
        assert!(wb.is_none());
    }

    #[test]
    fn phase_end_is_clamped_to_duration() {
        let a = tl(100.0, &[("p", 80.0, 130.0)]);
        let (wa, _) = compare_windows(
            &CompareCut::Phase {
                phase_id: "p".into(),
                instance: 1,
                up_to: None,
            },
            &a,
            &a,
        );
        assert_eq!(wa.unwrap().end, 100.0);
    }

    fn player(name: &str, discipline: &str, role: &str, dps: f64) -> RaidOverviewRow {
        RaidOverviewRow {
            name: name.into(),
            entity_type: "Player".into(),
            discipline_name: Some(discipline.into()),
            role_icon: Some(role.into()),
            dps,
            ..Default::default()
        }
    }

    fn names(a: &[RaidOverviewRow], b: &[RaidOverviewRow]) -> Vec<(String, String, PairedBy)> {
        let n = |rows: &[RaidOverviewRow], i: Option<usize>| i.map(|i| rows[i].name.clone()).unwrap_or_default();
        pair_players(a, b, |r| r.dps)
            .into_iter()
            .map(|(x, y, by)| (n(a, x), n(b, y), by))
            .collect()
    }

    #[test]
    fn same_name_pairs_before_same_discipline() {
        let a = [
            player("Vexa", "Lightning", "dps", 30.0),
            player("Korrin", "Lightning", "dps", 40.0),
        ];
        let b = [
            player("Halcyon", "Lightning", "dps", 50.0),
            player("Vexa", "Lightning", "dps", 20.0),
        ];
        let rows = names(&a, &b);
        assert!(rows.contains(&("Vexa".into(), "Vexa".into(), PairedBy::Name)));
        assert!(rows.contains(&("Korrin".into(), "Halcyon".into(), PairedBy::Discipline)));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn same_name_in_another_role_pairs_by_role_instead() {
        let a = [
            player("Vexa", "Seer", "healer", 5.0),
            player("Korrin", "Corruption", "healer", 6.0),
        ];
        let b = [
            player("Vexa", "Balance", "dps", 30.0),
            player("Halcyon", "Medicine", "healer", 7.0),
        ];
        let rows = names(&a, &b);
        assert!(!rows.iter().any(|(x, y, _)| x == "Vexa" && y == "Vexa"));
        assert!(rows.iter().any(|(x, y, _)| x != "Vexa" && y == "Halcyon"));
    }

    #[test]
    fn mirror_disciplines_pair_as_one() {
        let rows = names(
            &[player("A1", "Lightning", "dps", 1.0)],
            &[player("B1", "Telekinetics", "dps", 1.0)],
        );
        assert_eq!(rows, vec![("A1".into(), "B1".into(), PairedBy::Discipline)]);
    }

    #[test]
    fn same_discipline_pairs_best_with_best() {
        let a = [
            player("A-low", "Arsenal", "dps", 10.0),
            player("A-high", "Arsenal", "dps", 40.0),
        ];
        let b = [
            player("B-high", "Arsenal", "dps", 45.0),
            player("B-low", "Arsenal", "dps", 12.0),
        ];
        let rows = names(&a, &b);
        assert!(rows.contains(&("A-high".into(), "B-high".into(), PairedBy::Discipline)));
        assert!(rows.contains(&("A-low".into(), "B-low".into(), PairedBy::Discipline)));
    }

    #[test]
    fn role_pairs_what_discipline_could_not_and_the_rest_is_one_sided() {
        let a = [
            player("Tank-A", "Immortal", "tank", 5.0),
            player("Dps-A", "Arsenal", "dps", 30.0),
        ];
        let b = [player("Tank-B", "Darkness", "tank", 6.0)];
        let rows = names(&a, &b);
        assert!(rows.contains(&("Tank-A".into(), "Tank-B".into(), PairedBy::Role)));
        assert!(rows.contains(&("Dps-A".into(), String::new(), PairedBy::Unpaired)));
        assert_eq!(rows.len(), 2);
    }
}
