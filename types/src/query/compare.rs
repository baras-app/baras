//! Compare: two pulls side by side over a matching window of each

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

/// A pull and where it falls among its log's pulls of the boss ("Pull 2 of 5")
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparePull {
    pub row: PullRow,
    pub number: u16,
    pub of: u16,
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
        .map(|(row, (number, of))| ComparePull { row, number, of })
        .collect()
}

/// Which part of each pull is compared
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CompareCut {
    WholePull,
    /// Both sides end at the shorter pull's duration, or at `up_to` when that is earlier
    SameLength {
        up_to: Option<f32>,
    },
    /// Each side's own span of this phase (its first instance)
    Phase {
        phase_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareSideData {
    pub timeline: EncounterTimeline,
    /// None when this side never reached the chosen phase
    pub window: Option<TimeRange>,
    pub players: Vec<RaidOverviewRow>,
    /// Players' summed damage, effective healing and damage taken per second, over time
    pub raid_damage: Vec<TimeSeriesPoint>,
    pub raid_healing: Vec<TimeSeriesPoint>,
    pub raid_taken: Vec<TimeSeriesPoint>,
    pub taken_by_ability: Vec<AbilityBreakdown>,
    pub deaths: Vec<PlayerDeath>,
    /// Off-GCD and defensive presses, one row per player
    pub cooldowns: Vec<CastRow>,
    /// Casts of the bosses, one row per boss
    pub boss_casts: Vec<CastRow>,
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
    /// Per second over time: damage, effective healing, damage taken
    pub damage: Vec<TimeSeriesPoint>,
    pub healing: Vec<TimeSeriesPoint>,
    pub taken: Vec<TimeSeriesPoint>,
    pub damage_abilities: Vec<AbilityBreakdown>,
    pub healing_abilities: Vec<AbilityBreakdown>,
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

impl Default for CompareCut {
    fn default() -> Self {
        Self::SameLength { up_to: None }
    }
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
        CompareCut::SameLength { up_to } => {
            let end = da.min(db).min(up_to.unwrap_or(f32::MAX)).max(0.0);
            (Some(TimeRange::full(end)), Some(TimeRange::full(end)))
        }
        CompareCut::Phase { phase_id } => {
            let span = |t: &EncounterTimeline| {
                let p = t.phases.iter().find(|p| &p.phase_id == phase_id)?;
                let end = p.end_secs.min(t.duration_secs);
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

/// Rows of the player table: indexes into `a` and `b`. The same player
/// first, then the same discipline (mirrors as one), then the same role;
/// within a discipline or role the highest `rank` on each side go together.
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
    let name = |r: &RaidOverviewRow| Some(r.name.clone());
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
    fn same_length_cuts_both_at_shorter_pull() {
        let (a, b) = compare_windows(
            &CompareCut::SameLength { up_to: None },
            &tl(342.0, &[]),
            &tl(428.0, &[]),
        );
        assert_eq!((a.unwrap().end, b.unwrap().end), (342.0, 342.0));
    }

    #[test]
    fn up_to_moves_cut_earlier_but_never_past_shorter_pull() {
        let c = |u| {
            compare_windows(
                &CompareCut::SameLength { up_to: Some(u) },
                &tl(342.0, &[]),
                &tl(428.0, &[]),
            )
        };
        assert_eq!(c(60.0).1.unwrap().end, 60.0);
        assert_eq!(c(900.0).1.unwrap().end, 342.0);
    }

    #[test]
    fn whole_pull_ends_at_each_sides_own_duration() {
        let (a, b) = compare_windows(&CompareCut::WholePull, &tl(342.0, &[]), &tl(428.0, &[]));
        assert_eq!((a.unwrap().end, b.unwrap().end), (342.0, 428.0));
    }

    #[test]
    fn phase_uses_each_sides_own_span() {
        let a = tl(342.0, &[("kephess", 150.0, 262.0)]);
        let b = tl(428.0, &[("kephess", 138.0, 228.0)]);
        let (wa, wb) = compare_windows(
            &CompareCut::Phase {
                phase_id: "kephess".into(),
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
            },
            &a,
            &b,
        );
        assert!(wa.is_none() && wb.is_some());
    }

    #[test]
    fn phase_end_is_clamped_to_duration() {
        let a = tl(100.0, &[("p", 80.0, 130.0)]);
        let (wa, _) = compare_windows(&CompareCut::Phase { phase_id: "p".into() }, &a, &a);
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
