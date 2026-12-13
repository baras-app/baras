//! Compare's pull picker: which pulls a filter keeps, the one-click
//! baselines, and the pulls in the list

use crate::history::{discipline_mirror, keeps};

use super::{CompareCandidates, ComparePull};

/// Narrows the picker's pulls; kept per pop-up, not saved
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompareFilter {
    /// Run tags: a pull carrying any of them is kept
    pub tags: Vec<String>,
    /// Logging characters
    pub characters: Vec<String>,
    /// Game patches ("7.9"); starts as the opened pull's major
    pub patches: Vec<String>,
    pub kills_only: bool,
}

impl CompareFilter {
    pub fn keeps(&self, p: &ComparePull) -> bool {
        (!self.kills_only || p.row.success)
            && keeps(&self.characters, &p.row.character)
            && keeps(&self.patches, &p.row.game_version)
            && (self.tags.is_empty() || p.row.tags.iter().any(|t| self.tags.contains(t)))
    }
}

/// Every patch among the candidates of the opened pull's major ("7.x"):
/// minor patches compare well enough, a new major does not
pub fn default_patches(c: &CompareCandidates) -> Vec<String> {
    let major = |v: &str| v.split('.').next().unwrap_or_default().to_string();
    let opened = major(&c.a.row.game_version);
    let mut out: Vec<String> = std::iter::once(&c.a)
        .chain(&c.others)
        .map(|p| p.row.game_version.clone())
        .filter(|v| !v.is_empty() && major(v) == opened)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A one-click pick at the top of the picker
#[derive(Debug, Clone, PartialEq)]
pub enum Baseline {
    BestKill,
    BestTonight,
    Previous,
    /// The character's best in this discipline (mirrors as one)
    MyBestDiscipline(String),
    /// The character's best in any discipline of the same role
    MyBestOverall,
    /// The character's best total on this boss challenge
    MyBestChallenge(String),
}

impl Baseline {
    pub fn label(&self) -> String {
        match self {
            Self::BestKill => "Best Kill".into(),
            Self::BestTonight => "Best Tonight".into(),
            Self::Previous => "Previous Attempt".into(),
            Self::MyBestDiscipline(d) => format!("My Best {d}"),
            Self::MyBestOverall => "My Best Overall".into(),
            Self::MyBestChallenge(c) => format!("My Best {c}"),
        }
    }

    /// What the pick is, for its tooltip
    pub fn about(&self) -> String {
        const RATE: &str = "highest DPS, or EHPS as a healer,";
        match self {
            Self::BestKill => "The fastest kill".into(),
            Self::BestTonight => "Tonight's fastest kill, else the wipe that took the boss lowest".into(),
            Self::Previous => "The pull before this one".into(),
            Self::MyBestDiscipline(d) => format!("Your {RATE} as {d}"),
            Self::MyBestOverall => format!("Your {RATE} in any discipline of this role"),
            Self::MyBestChallenge(c) => format!("Your best {c} result"),
        }
    }
}

fn same(x: &ComparePull, y: &ComparePull) -> bool {
    (x.row.filename.as_str(), x.row.start_ms) == (y.row.filename.as_str(), y.row.start_ms)
}

/// The opened pull and every candidate, newest first
pub fn pool(c: &CompareCandidates) -> Vec<ComparePull> {
    let mut out: Vec<ComparePull> = std::iter::once(&c.a).chain(&c.others).cloned().collect();
    out.sort_by(|x, y| y.row.timestamp.cmp(&x.row.timestamp));
    out
}

/// The attempt before the opened pull, else the first one after it, among
/// the pulls of the default patches (the list hides the rest), else among all.
/// `others` is newest first; ISO start times sort as text.
pub fn default_b(c: &CompareCandidates) -> Option<ComparePull> {
    let opened = &c.a.row.timestamp;
    let patches = default_patches(c);
    let pick = |pulls: Vec<&ComparePull>| {
        pulls
            .iter()
            .find(|p| &p.row.timestamp < opened)
            .or_else(|| pulls.last())
            .map(|p| (*p).clone())
    };
    pick(
        c.others
            .iter()
            .filter(|p| keeps(&patches, &p.row.game_version))
            .collect(),
    )
    .or_else(|| pick(c.others.iter().collect()))
}

/// The highest of `pulls` by `value`; pulls without one never win
fn best_by<'a>(
    pulls: impl Iterator<Item = &'a ComparePull>,
    value: impl Fn(&ComparePull) -> Option<f64>,
) -> Option<&'a ComparePull> {
    pulls
        .filter_map(|p| Some((p, value(p)?)))
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(p, _)| p)
}

/// The fastest kill among `pulls`
fn fastest_kill<'a>(pulls: impl Iterator<Item = &'a ComparePull>) -> Option<&'a ComparePull> {
    best_by(pulls.filter(|p| p.row.success), |p| {
        Some(-(p.row.duration_seconds as f64))
    })
}

/// The one-click picks, each resolved within `filter`; ones that resolve to
/// nothing or to `other_side` are left out. `show_mine` adds the bests of the
/// opened pull's character (or the filter's characters).
pub fn baselines(
    c: &CompareCandidates,
    filter: &CompareFilter,
    other_side: &ComparePull,
    show_mine: bool,
) -> Vec<(Baseline, ComparePull)> {
    let pulls: Vec<ComparePull> = pool(c)
        .into_iter()
        .filter(|p| filter.keeps(p) && !same(p, other_side))
        .collect();
    let mut out: Vec<(Baseline, &ComparePull)> = Vec::new();
    if !c.is_dummy {
        if let Some(p) = fastest_kill(pulls.iter()) {
            out.push((Baseline::BestKill, p));
        }
        if let Some(run) = c.a.run {
            let tonight = || pulls.iter().filter(|p| p.run == Some(run));
            let lowest = || best_by(tonight(), |p| p.row.boss_hp_pct.map(|hp| -(hp as f64)));
            if let Some(p) = fastest_kill(tonight()).or_else(lowest) {
                out.push((Baseline::BestTonight, p));
            }
        }
    }
    if let Some(prev) = default_b(c)
        && let Some(p) = pulls.iter().find(|p| same(p, &prev))
    {
        out.push((Baseline::Previous, p));
    }

    // ─── The character's own bests ───────────────────────────────────────────
    if !(show_mine || c.is_dummy) {
        return out.into_iter().map(|(b, p)| (b, p.clone())).collect();
    }
    let chars = if filter.characters.is_empty() {
        std::slice::from_ref(&c.a.row.character)
    } else {
        filter.characters.as_slice()
    };
    let mine = || pulls.iter().filter(|p| chars.contains(&p.row.character));
    let healer = c.a.row.role.as_deref() == Some("Healer");
    let value = |p: &ComparePull| {
        let r = &p.row;
        if healer { r.ehps.or(r.hps) } else { r.dps }.map(|v| v as f64)
    };
    let class = |d: &str| discipline_mirror(d).map_or(d, |(first, _)| first).to_string();
    let mut by_discipline = None;
    if let Some(d) = c.a.row.discipline.as_deref() {
        let same_class = |p: &&ComparePull| p.row.discipline.as_deref().map(class) == Some(class(d));
        by_discipline = best_by(mine().filter(same_class), value);
        if let Some(p) = by_discipline {
            out.push((Baseline::MyBestDiscipline(d.to_string()), p));
        }
    }
    if !c.is_dummy {
        let same_role = |p: &&ComparePull| p.row.role == c.a.row.role;
        if let Some(p) = best_by(mine().filter(same_role), value)
            && by_discipline.is_none_or(|d| !same(d, p))
        {
            out.push((Baseline::MyBestOverall, p));
        }
        for ch in c.a.row.challenges.iter().filter(|ch| !ch.neutral) {
            let score = |p: &ComparePull| {
                let v = p.row.challenges.iter().find(|x| x.name == ch.name)?;
                Some(v.per_second.map_or(v.value as f64, f64::from))
            };
            if let Some(p) = best_by(mine(), score) {
                out.push((Baseline::MyBestChallenge(ch.name.clone()), p));
            }
        }
    }
    out.into_iter().map(|(b, p)| (b, p.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{PullChallenge, PullRow};
    use crate::{CompareCandidates, ComparePull};

    /// A pull of the logging character `ch`; `ts` is the day and hour ("12-10 20")
    fn pull(ch: &str, disc: &str, role: &str, run: Option<u32>, ts: &str, success: bool, secs: i64) -> ComparePull {
        let (day, hour) = ts.split_once(' ').unwrap_or((ts, "20"));
        ComparePull {
            row: PullRow {
                filename: format!("{ch}-{day}.txt"),
                path: Some(format!("/logs/{ch}-{day}.txt")),
                start_ms: format!("{}{hour}", day.replace('-', "")).parse().unwrap(),
                character: ch.into(),
                timestamp: format!("2026-{day}T{hour}:00:00"),
                discipline: Some(disc.into()),
                role: Some(role.into()),
                success,
                duration_seconds: secs,
                ..Default::default()
            },
            number: 1,
            of: 1,
            run,
        }
    }

    fn with(mut p: ComparePull, f: impl FnOnce(&mut PullRow)) -> ComparePull {
        f(&mut p.row);
        p
    }

    fn cands(a: ComparePull, others: Vec<ComparePull>) -> CompareCandidates {
        CompareCandidates {
            a,
            others,
            is_dummy: false,
        }
    }

    fn found(list: &[(Baseline, ComparePull)], b: &Baseline) -> Option<i64> {
        list.iter().find(|(x, _)| x == b).map(|(_, p)| p.row.start_ms)
    }

    #[test]
    fn default_b_stays_inside_the_default_patches() {
        let v = |p: ComparePull, ver: &str| with(p, |r| r.game_version = ver.into());
        let a = v(pull("Vexa", "Lightning", "Dps", None, "12-17 21", false, 300), "8.0");
        let later = v(pull("Vexa", "Lightning", "Dps", None, "12-17 22", false, 300), "8.0");
        let old = v(pull("Vexa", "Lightning", "Dps", None, "12-10 20", true, 300), "7.7");
        let c = cands(a, vec![later.clone(), old]);
        // The previous pull is from the last major: the list would hide it
        assert_eq!(default_b(&c).map(|p| p.row.start_ms), Some(later.row.start_ms));
    }

    #[test]
    fn best_kill_is_the_fastest_kill() {
        let a = pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300);
        let fast = pull("Vexa", "Lightning", "Dps", None, "12-10 20", true, 250);
        let wipe = pull("Vexa", "Lightning", "Dps", None, "12-09 20", false, 200);
        let other = pull("Vexa", "Lightning", "Dps", None, "12-08 20", false, 100);
        let c = cands(a, vec![fast.clone(), wipe, other.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &other, false);
        assert_eq!(found(&got, &Baseline::BestKill), Some(fast.row.start_ms));
    }

    #[test]
    fn best_tonight_without_a_kill_is_the_lowest_wipe() {
        let a = with(pull("Vexa", "Lightning", "Dps", Some(0), "12-11 21", false, 300), |r| {
            r.boss_hp_pct = Some(40.0)
        });
        let low = with(pull("Vexa", "Lightning", "Dps", Some(0), "12-11 20", false, 300), |r| {
            r.boss_hp_pct = Some(8.0)
        });
        let other_night = with(pull("Vexa", "Lightning", "Dps", Some(1), "12-10 20", false, 300), |r| {
            r.boss_hp_pct = Some(2.0)
        });
        let away = pull("Vexa", "Lightning", "Dps", None, "12-01 20", false, 10);
        let c = cands(a, vec![low.clone(), other_night, away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, false);
        assert_eq!(found(&got, &Baseline::BestTonight), Some(low.row.start_ms));
    }

    #[test]
    fn a_baseline_on_the_other_side_is_left_out() {
        let a = pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300);
        let fast = pull("Vexa", "Lightning", "Dps", None, "12-10 20", true, 250);
        let c = cands(a, vec![fast.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &fast, false);
        assert_eq!(found(&got, &Baseline::BestKill), Some(c.a.row.start_ms));
        assert!(got.iter().all(|(_, p)| p.row.start_ms != fast.row.start_ms));
    }

    #[test]
    fn filter_that_matches_nothing_gives_no_baselines() {
        let a = pull("Vexa", "Lightning", "Dps", Some(0), "12-11 21", false, 300);
        let b = pull("Vexa", "Lightning", "Dps", Some(0), "12-11 20", false, 300);
        let c = cands(a.clone(), vec![b]);
        let filter = CompareFilter {
            kills_only: true,
            ..Default::default()
        };
        assert!(baselines(&c, &filter, &a, true).is_empty());
    }

    #[test]
    fn healer_best_falls_back_to_hps() {
        let healer = |ts, hps| {
            with(pull("Mira", "Corruption", "Healer", None, ts, true, 300), |r| {
                r.hps = Some(hps)
            })
        };
        let a = healer("12-11 21", 4000);
        let worse = healer("12-10 20", 5000);
        let best = healer("12-09 20", 7000);
        let away = healer("12-01 20", 1000);
        let c = cands(a, vec![worse, best.clone(), away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, true);
        assert_eq!(
            found(&got, &Baseline::MyBestDiscipline("Corruption".into())),
            Some(best.row.start_ms)
        );
    }

    #[test]
    fn overall_hidden_when_same_as_discipline() {
        let dps = |ts, dps| {
            with(pull("Vexa", "Lightning", "Dps", None, ts, true, 300), |r| {
                r.dps = Some(dps)
            })
        };
        let a = dps("12-11 21", 10);
        let best = with(dps("12-10 20", 30), |r| r.discipline = Some("Telekinetics".into()));
        let away = dps("12-01 20", 1);
        let c = cands(a, vec![best.clone(), away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, true);
        assert_eq!(
            found(&got, &Baseline::MyBestDiscipline("Lightning".into())),
            Some(best.row.start_ms)
        );
        assert_eq!(found(&got, &Baseline::MyBestOverall), None);
    }

    #[test]
    fn overall_is_the_best_of_the_same_role() {
        let dps = |disc, ts, dps| with(pull("Vexa", disc, "Dps", None, ts, true, 300), |r| r.dps = Some(dps));
        let a = dps("Lightning", "12-11 21", 10);
        let madness = dps("Madness", "12-10 20", 40);
        let healer = with(pull("Vexa", "Corruption", "Healer", None, "12-09 20", true, 300), |r| {
            r.dps = Some(90)
        });
        let away = dps("Lightning", "12-01 20", 1);
        let c = cands(a, vec![madness.clone(), healer, away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, true);
        assert_eq!(found(&got, &Baseline::MyBestOverall), Some(madness.row.start_ms));
    }

    #[test]
    fn best_challenge_uses_the_rate_when_there_is_one() {
        let ch = |ts, value, rate| {
            with(pull("Vexa", "Lightning", "Dps", None, ts, true, 300), |r| {
                r.challenges = vec![PullChallenge {
                    name: "Add Damage".into(),
                    value,
                    per_second: rate,
                    best_single: None,
                    neutral: false,
                }]
            })
        };
        let a = ch("12-11 21", 100, Some(1.0));
        let big_total = ch("12-10 20", 900, Some(2.0));
        let big_rate = ch("12-09 20", 300, Some(5.0));
        let away = ch("12-01 20", 1, None);
        let c = cands(a, vec![big_total, big_rate.clone(), away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, true);
        assert_eq!(
            found(&got, &Baseline::MyBestChallenge("Add Damage".into())),
            Some(big_rate.row.start_ms)
        );
    }

    #[test]
    fn a_challenge_with_no_better_direction_has_no_best() {
        let ch = |ts, value| {
            with(pull("Vexa", "Lightning", "Dps", None, ts, true, 300), |r| {
                r.challenges = vec![PullChallenge {
                    name: "Expulsion".into(),
                    value,
                    per_second: None,
                    best_single: None,
                    neutral: true,
                }]
            })
        };
        let away = ch("12-01 20", 1);
        let c = cands(ch("12-11 21", 100), vec![ch("12-10 20", 900), away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, true);
        assert_eq!(found(&got, &Baseline::MyBestChallenge("Expulsion".into())), None);
    }

    #[test]
    fn mine_hidden_unless_show_mine() {
        let a = with(pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300), |r| {
            r.dps = Some(1)
        });
        let b = with(pull("Vexa", "Lightning", "Dps", None, "12-10 20", true, 300), |r| {
            r.dps = Some(9)
        });
        let away = pull("Vexa", "Lightning", "Dps", None, "12-01 20", false, 300);
        let c = cands(a, vec![b, away.clone()]);
        let got = baselines(&c, &CompareFilter::default(), &away, false);
        assert!(!got.iter().any(|(x, _)| matches!(
            x,
            Baseline::MyBestDiscipline(_) | Baseline::MyBestOverall | Baseline::MyBestChallenge(_)
        )));
    }

    #[test]
    fn character_filter_replaces_the_opened_character() {
        let a = with(pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300), |r| {
            r.dps = Some(50)
        });
        let alt = with(pull("Korrin", "Lightning", "Dps", None, "12-10 20", true, 300), |r| {
            r.dps = Some(9)
        });
        let away = pull("Korrin", "Lightning", "Dps", None, "12-01 20", false, 300);
        let c = cands(a, vec![alt.clone(), away.clone()]);
        let filter = CompareFilter {
            characters: vec!["Korrin".into()],
            ..Default::default()
        };
        let got = baselines(&c, &filter, &away, true);
        assert_eq!(
            found(&got, &Baseline::MyBestDiscipline("Lightning".into())),
            Some(alt.row.start_ms)
        );
    }

    #[test]
    fn dummy_gets_best_and_previous_only() {
        let parse = |ts, dps| {
            with(pull("Vexa", "Lightning", "Dps", None, ts, true, 300), |r| {
                r.dps = Some(dps)
            })
        };
        let a = parse("12-11 21", 10);
        let best = parse("12-10 20", 30);
        let prev = parse("12-11 20", 20);
        let away = parse("12-01 20", 1);
        let mut c = cands(a, vec![prev.clone(), best.clone(), away.clone()]);
        c.is_dummy = true;
        let got = baselines(&c, &CompareFilter::default(), &away, false);
        let kinds: Vec<&Baseline> = got.iter().map(|(b, _)| b).collect();
        assert_eq!(
            kinds,
            vec![&Baseline::Previous, &Baseline::MyBestDiscipline("Lightning".into())]
        );
        assert_eq!(
            found(&got, &Baseline::MyBestDiscipline("Lightning".into())),
            Some(best.row.start_ms)
        );
    }

    #[test]
    fn patch_filter_keeps_picked_patches() {
        let on = |v: &str| {
            with(pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300), |r| {
                r.game_version = v.into()
            })
        };
        let filter = CompareFilter {
            patches: vec!["7.9".into()],
            ..Default::default()
        };
        assert!(filter.keeps(&on("7.9")));
        assert!(!filter.keeps(&on("8.0")));
    }

    #[test]
    fn default_patches_are_the_opened_pulls_major() {
        let on = |ts, v: &str| {
            with(pull("Vexa", "Lightning", "Dps", None, ts, true, 300), |r| {
                r.game_version = v.into()
            })
        };
        let c = cands(
            on("12-11 21", "7.9"),
            vec![on("12-10 20", "7.8"), on("12-09 20", "8.0"), on("12-08 20", "6.4")],
        );
        assert_eq!(default_patches(&c), vec!["7.8".to_string(), "7.9".to_string()]);
    }

    #[test]
    fn tags_filter_keeps_any_tag() {
        let tagged = |tags: &[&str]| {
            with(pull("Vexa", "Lightning", "Dps", None, "12-11 21", true, 300), |r| {
                r.tags = tags.iter().map(|t| t.to_string()).collect()
            })
        };
        let filter = CompareFilter {
            tags: vec!["Team B".into(), "Prog".into()],
            ..Default::default()
        };
        assert!(filter.keeps(&tagged(&["Prog"])));
        assert!(!filter.keeps(&tagged(&["Team A"])));
        assert!(!filter.keeps(&tagged(&[])));
        assert!(CompareFilter::default().keeps(&tagged(&[])));
    }

    #[test]
    fn pool_is_newest_first_with_the_opened_pull() {
        let a = pull("Vexa", "Lightning", "Dps", None, "12-10 21", true, 300);
        let newer = pull("Vexa", "Lightning", "Dps", None, "12-11 20", true, 300);
        let older = pull("Vexa", "Lightning", "Dps", None, "12-09 20", true, 300);
        let c = cands(a.clone(), vec![newer.clone(), older.clone()]);
        let got: Vec<i64> = pool(&c).iter().map(|p| p.row.start_ms).collect();
        assert_eq!(got, vec![newer.row.start_ms, a.row.start_ms, older.row.start_ms]);
    }
}
