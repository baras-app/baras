//! Compare: each side's pulls live in its own `compare/{a|b}/` dir, queried
//! through that side's `QueryContext`. A pull of the open log is hard-linked in
//! from the session dir; any other log is parsed there by the worker. Nothing
//! is read from the session in place, so a new live log never pulls a side away.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use baras_analysis::query::{QueryContext, QueryContextGuard, QueryError, RecapFight};
use baras_analysis::storage::{FightFile, FightRows, fight_filename};
use baras_core::history::{DUMMY_GROUP, start_ms};
use baras_engine::fight::summary::{ChallengePlayerSummary, FinishedFight};
use baras_engine::shown;
use baras_types::history::{PullFilter, challenge_is_neutral, discipline_mirror};
use baras_types::{
    ChallengeShows, ChallengeValue, CompareCandidates, CompareChallenge, CompareCut, CompareData, CompareLines,
    ComparePlayerSide, ComparePlayers, ComparePull, CompareReplay, CompareSide, CompareSideData, DataTab,
    EncounterTimeline, GroupMetric, GroupTimeSeries, PlayerDeath, ReplayEntityKind, TimeRange, TimeSeriesPoint,
    compare_windows, number_pulls,
};
use tracing::warn;

use super::ServiceHandle;
use super::history;
use super::player_icons::{enrich_overview, icons_by_name};
use super::query::apply_replay_icons;
use crate::state::{MutexExt, SharedState};

pub struct CompareLog {
    log: PathBuf,
    dir: PathBuf,
    files: FilesByStart,
}

/// Names of pull files by the `start_ms` of the fight in them
type FilesByStart = HashMap<i64, OsString>;

impl CompareLog {
    fn file(&self, start_ms: i64) -> Option<PathBuf> {
        let path = self.dir.join(self.files.get(&start_ms)?);
        path.exists().then_some(path)
    }
}

fn files_by_start(dir: &Path) -> std::io::Result<FilesByStart> {
    let mut names: Vec<OsString> = std::fs::read_dir(dir)?.flatten().map(|e| e.file_name()).collect();
    names.sort();
    let mut files = FilesByStart::new();
    for name in names {
        match FightFile::open(&dir.join(&name)) {
            Ok(pull) => {
                if let Some(fight) = pull.fight {
                    files.entry(start_ms(&fight)).or_insert(name);
                }
            }
            Err(e) => warn!(error = %e, "Left a pull out of Compare"),
        }
    }
    Ok(files)
}

/// Older ones are removed. Never reused: on Windows a parquet a query still has open can't
/// be deleted, and a leftover must not be read as the new log's encounter.
fn next_subdir(root: &Path) -> std::io::Result<PathBuf> {
    let mut next = 1u32;
    for entry in std::fs::read_dir(root)?.flatten() {
        if let Some(n) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) {
            next = next.max(n + 1);
        }
        let path = entry.path();
        let removed = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = removed {
            warn!(path = %shown(&path), error = %e, "Failed to remove old compare data");
        }
    }
    let dir = root.join(next.to_string());
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// A hard link where the disk allows (no copy, and it outlives `from`'s removal), else a copy
fn link_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::hard_link(from, to).is_err() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

fn share_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)?.flatten() {
        link_file(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    A = 0,
    B = 1,
}

impl Side {
    fn other(self) -> Self {
        match self {
            Side::A => Side::B,
            Side::B => Side::A,
        }
    }

    fn dir_name(self) -> &'static str {
        match self {
            Side::A => "a",
            Side::B => "b",
        }
    }
}

async fn clear_side(shared: &SharedState, side: Side) {
    shared.compare_logs[side as usize].locked().take();
    shared.compare_query_contexts[side as usize].clear().await;
}

struct OpenLog {
    dir: PathBuf,
    /// Number of the wanted pull's file
    file: Option<u32>,
    /// The pull itself, while its file is not written
    unwritten: Option<Arc<FightRows>>,
}

impl ServiceHandle {
    /// A pull of the open log is linked in; any other log is parsed whole, or shared when the other
    /// side already parsed it. Each side keeps its own files.
    async fn ensure_compare_pull(
        &self,
        side: Side,
        log: &Path,
        start_ms: i64,
        open: Option<OpenLog>,
    ) -> Result<(), String> {
        let wanted = &self.shared.compare_wanted[side as usize];
        *wanted.locked() = Some(log.to_path_buf());
        // One parse at a time: a second request waits, then finds the pull loaded
        let _parsing = self.shared.compare_parse.lock().await;
        // A newer pick of another log on this side: its result would be thrown away
        if wanted.locked().as_deref() != Some(log) {
            return Err("Superseded by a newer pick".into());
        }
        let slot = &self.shared.compare_logs[side as usize];
        let held_log = slot
            .locked()
            .as_ref()
            .filter(|c| c.log == log)
            .map(|c| (c.dir.clone(), c.files.clone()));
        if slot
            .locked()
            .as_ref()
            .is_some_and(|c| c.log == log && c.file(start_ms).is_some())
        {
            return Ok(());
        }
        let root = baras_core::session_folders::compare_dir()
            .map(|d| d.join(side.dir_name()))
            .map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        if let Some(open) = open {
            let name = fight_filename(open.file.ok_or("Pull not found in its log")?);
            // Pulls of the same open log gather in one dir; another log starts a fresh one
            let (dir, mut files) = match held_log {
                Some(held) => held,
                None => {
                    clear_side(&self.shared, side).await;
                    (next_subdir(&root).map_err(|e| e.to_string())?, FilesByStart::new())
                }
            };
            match open.unwritten {
                Some(pull) => pull.write(&dir).map_err(|e| e.to_string())?,
                None => link_file(&open.dir.join(&name), &dir.join(&name)).map_err(|e| e.to_string())?,
            }
            files.insert(start_ms, name.into());
            *slot.locked() = Some(CompareLog {
                log: log.to_path_buf(),
                dir,
                files,
            });
            return Ok(());
        }
        // Release the old parquet before its directory is removed
        clear_side(&self.shared, side).await;
        let mut dir = next_subdir(&root).map_err(|e| e.to_string())?;
        let parsed = self.shared.compare_logs[side.other() as usize]
            .locked()
            .as_ref()
            .filter(|c| c.log == log && c.file(start_ms).is_some())
            .map(|c| (c.dir.clone(), c.files.clone()));
        let shared = match parsed {
            Some((from, files)) => match share_files(&from, &dir) {
                Ok(()) => Some(files),
                Err(e) => {
                    warn!(error = %e, "Failed to share the other side's compare parse");
                    // A fresh dir: the worker never writes over a partial share
                    dir = next_subdir(&root).map_err(|e| e.to_string())?;
                    None
                }
            },
            None => None,
        };
        let files = match shared {
            Some(files) => files,
            None => {
                let definitions_dir = crate::paths::bundled_encounters_dir(&self.app_handle);
                history::run_worker(log, "compare", &dir, definitions_dir.as_deref()).await?;
                files_by_start(&dir).map_err(|e| e.to_string())?
            }
        };
        *slot.locked() = Some(CompareLog {
            log: log.to_path_buf(),
            dir,
            files,
        });
        Ok(())
    }
}

/// In ms
const BUCKET_MS: i64 = 2000;

struct Located<'a> {
    ctx: &'a QueryContext,
    parquet: PathBuf,
}

impl ServiceHandle {
    async fn open_pull_key(&self, fight_id: u32) -> Option<(String, String, i64)> {
        self.shared
            .read_session(|session| {
                let path = session.path();
                let filename = path.file_name()?.to_str()?.to_string();
                let start = start_ms(session.finished_fight(fight_id.into())?);
                Some((path.to_string_lossy().into_owned(), filename, start))
            })
            .await?
    }

    /// `filename` + `start_ms` come from History
    pub async fn compare_candidates(
        &self,
        filename: Option<String>,
        start_ms: Option<i64>,
        fight_id: Option<u32>,
    ) -> Result<CompareCandidates, String> {
        let (open_path, filename, start_ms) = match (filename, start_ms, fight_id) {
            (Some(f), Some(ms), _) => (None, f, ms),
            (_, _, Some(idx)) => {
                let (path, f, ms) = self.open_pull_key(idx).await.ok_or("Pull not found in the open log")?;
                (Some(path), f, ms)
            }
            _ => return Err("No pull given".into()),
        };
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        self.with_pull_index(move |index| {
            let meta = shared.library_meta.locked();
            let mut a = index
                .rows_for(&filename)
                .iter()
                .find(|r| r.start_ms == start_ms)?
                .clone();
            let is_dummy = a.operation == DUMMY_GROUP;
            // A dummy parse compares with the same discipline (mirrors as one) on the same dummy health
            let dummy_keys: Option<Vec<(String, i64)>> = is_dummy.then(|| {
                let parses = index.dummy_parses();
                let class = |d: Option<&str>| d.map(|d| discipline_mirror(d).map_or(d, |(first, _)| first).to_string());
                let mine = parses
                    .iter()
                    .find(|d| d.filename == a.filename && d.start_ms == a.start_ms);
                parses
                    .iter()
                    .filter(|d| {
                        mine.is_some_and(|m| {
                            d.dummy_hp == m.dummy_hp && class(d.discipline.as_deref()) == class(m.discipline.as_deref())
                        })
                    })
                    .map(|d| (d.filename.clone(), d.start_ms))
                    .collect()
            });
            let filter = PullFilter {
                flashpoints: true,
                ..Default::default()
            };
            // Every pull of the boss, so each is numbered within its own log
            let mut all = index.pulls(&a.operation, &a.boss, &filter, &catalog, &meta);
            all.sort_by(|x, y| y.timestamp.cmp(&x.timestamp));
            let same = |r: &baras_types::history::PullRow| {
                (r.filename.as_str(), r.start_ms) == (a.filename.as_str(), a.start_ms)
            };
            let mut numbered = number_pulls(all);
            // Raid nights: a pull in one is numbered among the boss's pulls of that night
            let run_keys = if is_dummy {
                Vec::new()
            } else {
                index.run_keys(&catalog, &meta)
            };
            // A pull's run is the first that holds its key
            let mut run_of: HashMap<(&str, i64), u32> = HashMap::new();
            for (i, keys) in run_keys.iter().enumerate() {
                for (f, ms) in keys {
                    run_of.entry((f.as_str(), *ms)).or_insert(i as u32);
                }
            }
            let mut per_run: HashMap<u32, Vec<&str>> = HashMap::new();
            for p in &mut numbered {
                p.run = run_of.get(&(p.row.filename.as_str(), p.row.start_ms)).copied();
            }
            for p in &numbered {
                if let Some(run) = p.run {
                    per_run.entry(run).or_default().push(&p.row.timestamp);
                }
            }
            for stamps in per_run.values_mut() {
                stamps.sort_unstable();
            }
            let places: Vec<Option<(u16, u16)>> = numbered
                .iter()
                .map(|p| {
                    let night = &per_run[&p.run?];
                    let upto = night.partition_point(|t| *t <= p.row.timestamp.as_str());
                    Some((upto as u16, night.len() as u16))
                })
                .collect();
            for (p, place) in numbered.iter_mut().zip(places) {
                if let Some((number, of)) = place {
                    (p.number, p.of) = (number, of);
                }
            }
            let mut me = numbered.iter().find(|p| same(&p.row)).cloned().unwrap_or(ComparePull {
                row: a.clone(),
                number: 1,
                of: 1,
                run: None,
            });
            // Index rows carry no path: `pulls` fills it per log. The open log's
            // own path is exact, so side A matches the session byte for byte
            a.path = open_path.or_else(|| me.row.path.clone());
            // Run tags are only on the rows `pulls` returns
            a.tags = std::mem::take(&mut me.row.tags);
            me.row = a.clone();
            numbered.retain(|p| {
                p.row.is_compare_candidate_for(&a)
                    && dummy_keys
                        .as_ref()
                        .is_none_or(|keys| keys.iter().any(|(f, ms)| *f == p.row.filename && *ms == p.row.start_ms))
            });
            let (a, others) = (me, numbered);
            Some(CompareCandidates { a, others, is_dummy })
        })
        .await
        .flatten()
        .ok_or_else(|| "Pull not found in history".to_string())
    }

    async fn locate(&self, side: &CompareSide, which: Side) -> Result<Located<'_>, String> {
        let log = Path::new(&side.log);
        let open = self
            .shared
            .read_session(|session| {
                if session.path() != log {
                    return None;
                }
                let mut fights = session.fights().iter();
                let file = fights
                    .find(|fight| start_ms(fight) == side.start_ms)
                    .map(|fight| fight.fight_id as u32);
                Some(OpenLog {
                    dir: session.encounters_dir().to_path_buf(),
                    file,
                    unwritten: file.and_then(|file| session.unwritten_pull(file)),
                })
            })
            .await
            .flatten();
        self.ensure_compare_pull(which, log, side.start_ms, open).await?;
        let store = self.shared.compare_logs[which as usize].locked();
        let parquet = store
            .as_ref()
            .and_then(|c| c.file(side.start_ms))
            .ok_or("Pull not found in its log")?;
        Ok(Located {
            ctx: &self.shared.compare_query_contexts[which as usize],
            parquet,
        })
    }

    pub async fn compare_pulls(&self, a: CompareSide, b: CompareSide, cut: CompareCut) -> Result<CompareData, String> {
        let la = self.locate(&a, Side::A).await.map_err(load("pull A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("pull B"))?;
        let ga = la.ctx.register_parquet(&la.parquet).await.map_err(load("pull A"))?;
        let gb = lb.ctx.register_parquet(&lb.parquet).await.map_err(load("pull B"))?;
        let ta = ga.query().timeline().await.map_err(load("pull A"))?;
        let tb = gb.query().timeline().await.map_err(load("pull B"))?;
        let (wa, wb) = compare_windows(&cut, &ta, &tb);
        let fa = fight_of(&ga).map_err(load("pull A"))?;
        let fb = fight_of(&gb).map_err(load("pull B"))?;
        let (da, db) = tokio::join!(side_data(&ga, fa, ta, wa), side_data(&gb, fb, tb, wb));
        Ok(CompareData {
            a: da.map_err(load("pull A"))?,
            b: db.map_err(load("pull B"))?,
        })
    }
}

impl ServiceHandle {
    pub async fn compare_players(
        &self,
        a: CompareSide,
        b: CompareSide,
        cut: CompareCut,
        player_a: String,
        player_b: String,
    ) -> Result<ComparePlayers, String> {
        let la = self.locate(&a, Side::A).await.map_err(load("player A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("player B"))?;
        let ga = la.ctx.register_parquet(&la.parquet).await.map_err(load("player A"))?;
        let gb = lb.ctx.register_parquet(&lb.parquet).await.map_err(load("player B"))?;
        let ta = ga.query().timeline().await.map_err(load("player A"))?;
        let tb = gb.query().timeline().await.map_err(load("player B"))?;
        let (wa, wb) = compare_windows(&cut, &ta, &tb);
        let (da, db) = tokio::join!(player_data(&ga, wa, &player_a), player_data(&gb, wb, &player_b));
        Ok(ComparePlayers {
            a: da.map_err(load("player A"))?,
            b: db.map_err(load("player B"))?,
        })
    }
}

impl ServiceHandle {
    pub async fn compare_replay(&self, a: CompareSide, b: CompareSide) -> Result<CompareReplay, String> {
        let la = self.locate(&a, Side::A).await.map_err(load("the replay of pull A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("the replay of pull B"))?;
        let (mut ra, mut rb, boss) = {
            let ga = la
                .ctx
                .register_parquet(&la.parquet)
                .await
                .map_err(load("the replay of pull A"))?;
            let gb = lb
                .ctx
                .register_parquet(&lb.parquet)
                .await
                .map_err(load("the replay of pull B"))?;
            let (qa, qb) = (ga.query(), gb.query());
            let (ra, rb) = tokio::join!(qa.replay(), qb.replay());
            let (mut ra, mut rb) = (
                ra.map_err(load("the replay of pull A"))?,
                rb.map_err(load("the replay of pull B"))?,
            );
            let fight = fight_of(&ga).map_err(load("the replay of pull A"))?;
            apply_replay_icons(&mut ra, fight);
            apply_replay_icons(&mut rb, fight_of(&gb).map_err(load("the replay of pull B"))?);
            let boss = fight.boss_name.clone().map(|name| (fight.area_id, name));
            (ra, rb, boss)
        };
        // The definition's bosses too, as the Replay tab marks them; both pulls are the same boss
        let boss_ids: Vec<i64> = self
            .shared
            .read_session(|session| {
                let (area_id, name) = boss?;
                let mut bosses = session.load_area_definitions(area_id)?.bosses.into_iter();
                let boss = bosses.find(|boss| boss.name == name)?;
                Some(boss.boss_npc_ids().collect())
            })
            .await
            .flatten()
            .unwrap_or_default();
        for data in [&mut ra, &mut rb] {
            for entity in data.entities.iter_mut().filter(|e| e.kind == ReplayEntityKind::Npc) {
                entity.is_boss |= boss_ids.contains(&entity.npc_id);
            }
            data.activations.clear();
            data.casts.clear();
            data.effects.clear();
        }
        Ok(CompareReplay { a: ra, b: rb })
    }
}

fn load<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
    move |e| format!("Failed to load {what}: {e}")
}

fn fight_of<'a>(guard: &'a QueryContextGuard<'_>) -> Result<&'a FinishedFight, String> {
    guard.fight().ok_or_else(|| "The pull has no summary".to_string())
}

async fn running_lines(
    q: &baras_analysis::query::FightQuery<'_>,
    w: &TimeRange,
    player: Option<&str>,
) -> Result<CompareLines, QueryError> {
    let line = async |metric| {
        let group = q.group_over_time(BUCKET_MS, metric, Some(w), player).await?;
        Ok::<_, QueryError>(raid_running(&group, w))
    };
    Ok(CompareLines {
        damage: line(GroupMetric::Damage).await?,
        boss_damage: line(GroupMetric::BossDamage).await?,
        healing: line(GroupMetric::Healing).await?,
        healing_taken: line(GroupMetric::HealingTaken).await?,
        taken: line(GroupMetric::DamageTaken).await?,
        threat: line(GroupMetric::Threat).await?,
    })
}

async fn player_data(
    guard: &QueryContextGuard<'_>,
    window: Option<TimeRange>,
    name: &str,
) -> Result<ComparePlayerSide, QueryError> {
    let Some(w) = window else {
        return Ok(ComparePlayerSide::default());
    };
    let secs = Some(w.end - w.start);
    let q = guard.query();
    let abilities = async |tab| {
        q.query_breakdown(tab, Some(name), None, Some(&w), None, None, secs)
            .await
    };
    Ok(ComparePlayerSide {
        lines: running_lines(&q, &w, Some(name)).await?,
        damage_abilities: abilities(DataTab::Damage).await?,
        healing_abilities: abilities(DataTab::Healing).await?,
        healing_taken_abilities: abilities(DataTab::HealingTaken).await?,
        taken_abilities: abilities(DataTab::DamageTaken).await?,
        casts: q.query_player_casts(name, &w).await?,
    })
}

/// 0 at the window's start, then one point at each bucket's end (the last at the window's end).
/// The chart reads the running rate and the lead between the pulls off it.
fn raid_running(group: &GroupTimeSeries, w: &TimeRange) -> Vec<TimeSeriesPoint> {
    let buckets = group.series.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let len = group.bucket_secs.max(1.0);
    let point = |secs: f64, total: f64| TimeSeriesPoint {
        bucket_start_ms: (secs * 1000.0).round() as i64,
        total_value: total,
    };
    let mut total = 0.0;
    let mut out = vec![point(w.start as f64, 0.0)];
    for i in 0..buckets {
        total += group.series.iter().filter_map(|(_, v)| v.get(i)).sum::<f64>();
        let end = (group.start_secs + (i + 1) as f64 * len).min(w.end as f64);
        out.push(point(end, total));
    }
    out
}

/// Run-back deaths and the grace after exit combat are not part of the pull
fn in_pull(mut deaths: Vec<PlayerDeath>, duration_secs: f32) -> Vec<PlayerDeath> {
    deaths.retain(|d| (0.0..=duration_secs).contains(&d.death_time_secs));
    deaths
}

async fn side_data(
    guard: &QueryContextGuard<'_>,
    summary: &FinishedFight,
    timeline: EncounterTimeline,
    window: Option<TimeRange>,
) -> Result<CompareSideData, QueryError> {
    let q = guard.query();
    // The whole pull's deaths: the strips draw the whole pull, dimmed outside the window
    let mut deaths = in_pull(q.query_player_deaths(false).await?, timeline.duration_secs);
    let Some(w) = window else {
        return Ok(CompareSideData {
            timeline,
            window,
            players: Vec::new(),
            lines: CompareLines::default(),
            taken_by_ability: Vec::new(),
            deaths,
            cooldowns: Vec::new(),
            boss_casts: Vec::new(),
            challenges: challenges_of(summary),
            item_ratings: item_ratings_of(summary),
        });
    };
    let inside = |d: &PlayerDeath| (w.start..=w.end).contains(&d.death_time_secs);
    let asked: Vec<(&str, f32)> = deaths
        .iter()
        .filter(|d| inside(d))
        .map(|d| (d.name.as_str(), d.death_time_secs))
        .collect();
    let pull = RecapFight {
        end: Some(timeline.duration_secs),
        ..super::query::recap_pull(summary)
    };
    let blows = q.query_killing_blows(&asked, pull).await.unwrap_or_else(|e| {
        warn!(error = %e, "Killing blows not read, left out of the comparison");
        Vec::new()
    });
    for (d, (kb, stuck)) in deaths.iter_mut().filter(|d| inside(d)).zip(blows) {
        d.killed_by = kb
            .map(|k| k.ability_name)
            .or_else(|| stuck.map(|s| s.label().to_string()));
    }
    let secs = Some(w.end - w.start);
    let mut players = q.query_raid_overview(Some(&w), secs, false).await?;
    enrich_overview(&mut players, &icons_by_name(summary));
    let lines = running_lines(&q, &w, None).await?;
    let taken_by_ability = q
        .query_breakdown(
            DataTab::DamageTaken,
            None,
            None,
            Some(&w),
            Some(&["Player", "Companion"]),
            None,
            secs,
        )
        .await?;
    let (cooldowns, boss_casts) = q.query_compare_casts(&w).await?;
    Ok(CompareSideData {
        timeline,
        window,
        players,
        lines,
        taken_by_ability,
        deaths,
        cooldowns,
        boss_casts,
        challenges: challenges_of(summary),
        item_ratings: item_ratings_of(summary),
    })
}

fn item_ratings_of(summary: &FinishedFight) -> HashMap<String, u16> {
    summary
        .players
        .iter()
        .filter_map(|p| Some((p.name.clone(), p.item_rating?)))
        .collect()
}

fn challenges_of(summary: &FinishedFight) -> Vec<CompareChallenge> {
    let values = |players: &[ChallengePlayerSummary]| {
        players
            .iter()
            .map(|p| ChallengeValue {
                name: p.name.clone(),
                value: p.value as f64,
                per_second: p.per_second.map(f64::from),
            })
            .collect()
    };
    summary
        .challenges
        .iter()
        .map(|c| CompareChallenge {
            name: c.name.clone(),
            neutral: challenge_is_neutral(&format!("{:?}", c.metric)),
            shows: match (c.columns.shows_total(), c.columns.shows_per_second()) {
                (true, true) => ChallengeShows::TotalAndPerSecond,
                (false, true) => ChallengeShows::PerSecond,
                _ => ChallengeShows::Total,
            },
            total: values(&c.by_player),
            occurrences: c.occurrences.iter().map(|o| values(&o.by_player)).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use baras_types::{ChallengeColumns, ChallengeMetric};

    use super::*;

    #[test]
    fn next_compare_subdir_removes_older_ones_and_keeps_nothing_else() {
        let root = std::env::temp_dir().join(format!("baras_compare_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let first = next_subdir(&root).unwrap();
        std::fs::write(first.join("0001.parquet"), b"x").unwrap();
        let second = next_subdir(&root).unwrap();
        assert!(!first.exists() && second.exists() && second != first);
        assert_eq!(std::fs::read_dir(&second).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shared_parse_outlives_the_side_it_came_from() {
        let root = std::env::temp_dir().join(format!("baras_compare_share_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        let from = next_subdir(&a).unwrap();
        std::fs::write(from.join("0001.parquet"), b"x").unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let to = next_subdir(&b).unwrap();
        share_files(&from, &to).unwrap();
        // A moves on to another log: B keeps its files
        next_subdir(&a).unwrap();
        assert_eq!(std::fs::read(to.join("0001.parquet")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn linked_live_pull_outlives_the_session_dir() {
        let root = std::env::temp_dir().join(format!("baras_compare_link_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (session, side) = (root.join("session"), root.join("a"));
        std::fs::create_dir_all(&session).unwrap();
        std::fs::create_dir_all(&side).unwrap();
        std::fs::write(session.join("0003.parquet"), b"x").unwrap();
        link_file(&session.join("0003.parquet"), &side.join("0003.parquet")).unwrap();
        // A new live log clears the session dir
        std::fs::remove_dir_all(&session).unwrap();
        assert_eq!(std::fs::read(side.join("0003.parquet")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deaths_after_the_pull_ended_are_dropped() {
        let death = |t: f32| PlayerDeath {
            name: "Vexa".into(),
            death_time_secs: t,
            revive_time_secs: None,
            faction: None,
            is_local: false,
            local_kill: false,
            killed_by: None,
            stuck: None,
        };
        let kept = in_pull(vec![death(-2.0), death(0.0), death(90.0), death(95.0)], 90.0);
        let times: Vec<f32> = kept.iter().map(|d| d.death_time_secs).collect();
        assert_eq!(times, vec![0.0, 90.0]);
    }

    #[test]
    fn damage_taken_has_no_better_direction() {
        let summary = FinishedFight {
            challenges: vec![baras_engine::fight::summary::ChallengeSummary {
                id: "expulsion".into(),
                name: "Expulsion".into(),
                metric: ChallengeMetric::DamageTaken,
                total_value: 10,
                event_count: 1,
                duration_secs: 10.0,
                per_second: None,
                by_player: vec![],
                columns: ChallengeColumns::TotalOnly,
                color: None,
                occurrences: vec![],
                personal_best: true,
            }],
            ..Default::default()
        };
        assert!(challenges_of(&summary)[0].neutral);
    }

    #[test]
    fn a_total_and_rate_challenge_keeps_both() {
        let summary = FinishedFight {
            challenges: vec![baras_engine::fight::summary::ChallengeSummary {
                id: "burn".into(),
                name: "Burn".into(),
                metric: ChallengeMetric::Damage,
                total_value: 1000,
                event_count: 10,
                duration_secs: 10.0,
                per_second: Some(100.0),
                by_player: vec![ChallengePlayerSummary {
                    entity_id: 7,
                    name: "Vexa".into(),
                    value: 1000,
                    percent: 100.0,
                    per_second: Some(100.0),
                }],
                columns: ChallengeColumns::TotalPerSecond,
                color: None,
                occurrences: vec![],
                personal_best: true,
            }],
            ..Default::default()
        };
        let c = &challenges_of(&summary)[0];
        assert_eq!(c.shows, ChallengeShows::TotalAndPerSecond);
        assert!(!c.neutral);
        assert_eq!((c.total[0].value, c.total[0].per_second), (1000.0, Some(100.0)));
    }
}

#[cfg(test)]
mod raid_line_tests {
    use super::*;

    #[test]
    fn running_total_starts_at_zero_and_ends_on_the_window() {
        let group = GroupTimeSeries {
            start_secs: 10.0,
            bucket_secs: 5.0,
            series: vec![("A".into(), vec![50.0, 30.0]), ("B".into(), vec![25.0])],
        };
        let line = raid_running(&group, &TimeRange { start: 10.0, end: 18.0 });
        let got: Vec<(i64, f64)> = line.iter().map(|p| (p.bucket_start_ms, p.total_value)).collect();
        assert_eq!(got, vec![(10_000, 0.0), (15_000, 75.0), (18_000, 105.0)]);
    }
}
