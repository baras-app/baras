//! Compare: each side's pulls live in its own `compare/{a|b}/` dir, queried
//! through that side's `QueryContext`. A pull of the open log is hard-linked in
//! from the session dir; any other log is parsed there by the worker. Nothing
//! is read from the session in place, so a new live log never pulls a side away.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use baras_core::EncounterSummary;
use baras_core::encounter::summary::ChallengePlayerSummary;
use baras_core::history::{DUMMY_GROUP, start_ms_of};
use baras_core::query::{
    DataTab, EncounterTimeline, GroupMetric, GroupTimeSeries, QueryContext, QueryContextGuard, RecapPull, TimeRange,
    TimeSeriesPoint,
};
use baras_types::history::{PullFilter, challenge_is_neutral, discipline_mirror};
use baras_types::{
    ChallengeShows, ChallengeValue, CompareCandidates, CompareChallenge, CompareCut, CompareData, CompareLines,
    ComparePlayerSide, ComparePlayers, ComparePull, CompareReplay, CompareSide, CompareSideData, PlayerDeath,
    ReplayEntityKind, compare_windows, number_pulls,
};
use tauri::Manager;
use tracing::warn;

use super::ServiceHandle;
use super::handler::{apply_replay_icons, discipline_map, enrich_overview};
use super::history;
use crate::state::{MutexExt, SharedState};

/// The log behind one side: a whole parse, or the pulls linked from it while it was open
pub struct CompareLog {
    pub log: PathBuf,
    pub dir: PathBuf,
    pub encounters: Vec<EncounterSummary>,
}

impl CompareLog {
    /// The pull at `start_ms` and its parquet, when this side holds it
    fn pull(&self, start_ms: i64) -> Option<(&EncounterSummary, PathBuf)> {
        let summary = find_pull(&self.encounters, start_ms)?;
        let parquet = self
            .dir
            .join(baras_core::storage::encounter_filename(summary.encounter_id as u32));
        parquet.exists().then_some((summary, parquet))
    }
}

/// A fresh, empty subdirectory of `root` for one parse; older ones are
/// removed. Never reused: on Windows a parquet a query still has open can't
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
            warn!(path = %path.display(), error = %e, "Failed to remove old compare data");
        }
    }
    let dir = root.join(next.to_string());
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Give `to` the file `from`: a hard link where the disk allows (no copy, and
/// it outlives `from`'s removal), else a copy
fn link_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::hard_link(from, to).is_err() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// Give `to` the parse files of `from`
fn share_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)?.flatten() {
        link_file(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Which side of a comparison: index into the per-side compare state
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

/// Forget one side's compare log and release its parquet
async fn clear_side(shared: &SharedState, side: Side) {
    shared.compare_logs[side as usize].locked().take();
    shared.compare_query_contexts[side as usize].clear().await;
}

/// The open log's encounters dir and pulls, when `log` is the open log
type OpenLog = (PathBuf, Vec<EncounterSummary>);

impl ServiceHandle {
    /// Make the side hold the pull at `start_ms` of `log`. A pull of the open
    /// log is linked in; any other log is parsed whole, or shared when the other
    /// side already parsed it. Each side keeps its own files, so one side's next
    /// log never pulls the other's away.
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
        let held_log = slot.locked().as_ref().filter(|c| c.log == log).map(|c| c.dir.clone());
        if slot
            .locked()
            .as_ref()
            .is_some_and(|c| c.log == log && c.pull(start_ms).is_some())
        {
            return Ok(());
        }
        let root = baras_core::storage::compare_dir()
            .map(|d| d.join(side.dir_name()))
            .map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        if let Some((session_dir, encounters)) = open {
            let summary = find_pull(&encounters, start_ms).ok_or("Pull not found in its log")?;
            let name = baras_core::storage::encounter_filename(summary.encounter_id as u32);
            // Pulls of the same open log gather in one dir; another log starts a fresh one
            let dir = match held_log {
                Some(dir) => dir,
                None => {
                    clear_side(&self.shared, side).await;
                    next_subdir(&root).map_err(|e| e.to_string())?
                }
            };
            link_file(&session_dir.join(&name), &dir.join(&name)).map_err(|e| e.to_string())?;
            *slot.locked() = Some(CompareLog {
                log: log.to_path_buf(),
                dir,
                encounters,
            });
            return Ok(());
        }
        // Release the old parquet before its directory is removed
        clear_side(&self.shared, side).await;
        let mut dir = next_subdir(&root).map_err(|e| e.to_string())?;
        let parsed = self.shared.compare_logs[side.other() as usize]
            .locked()
            .as_ref()
            .filter(|c| c.log == log && c.pull(start_ms).is_some())
            .map(|c| (c.dir.clone(), c.encounters.clone()));
        let shared = match parsed {
            Some((from, encounters)) => match share_files(&from, &dir) {
                Ok(()) => Some(encounters),
                Err(e) => {
                    warn!(error = %e, "Failed to share the other side's compare parse");
                    // A fresh dir: the worker never writes over a partial share
                    dir = next_subdir(&root).map_err(|e| e.to_string())?;
                    None
                }
            },
            None => None,
        };
        let encounters = match shared {
            Some(encounters) => encounters,
            None => {
                let definitions_dir = self
                    .app_handle
                    .path()
                    .resolve("definitions/encounters", tauri::path::BaseDirectory::Resource)
                    .ok();
                history::run_worker(log, "compare", &dir, definitions_dir.as_deref())
                    .await?
                    .encounters
            }
        };
        *slot.locked() = Some(CompareLog {
            log: log.to_path_buf(),
            dir,
            encounters,
        });
        Ok(())
    }
}

/// Seconds between points of the Over Time charts, in ms
const BUCKET_MS: i64 = 2000;

/// One side located: its parquet, the context that serves it, its summary
struct Located<'a> {
    ctx: &'a QueryContext,
    parquet: PathBuf,
    summary: EncounterSummary,
}

fn find_pull(encounters: &[EncounterSummary], start_ms: i64) -> Option<&EncounterSummary> {
    encounters
        .iter()
        .find(|s| s.start_time.as_deref().and_then(start_ms_of) == Some(start_ms))
}

impl ServiceHandle {
    /// The open log's path, its file name and the pull key of one of its encounters
    async fn open_pull_key(&self, encounter_idx: u32) -> Option<(String, String, i64)> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?.read().await;
        let path = session.active_file.as_ref()?;
        let filename = path.file_name()?.to_str()?.to_string();
        let summaries = session.session_cache.as_ref()?.encounter_history.summaries();
        let summary = summaries.iter().find(|s| s.encounter_id == encounter_idx as u64)?;
        let start_ms = summary.start_time.as_deref().and_then(start_ms_of)?;
        Some((path.to_string_lossy().into_owned(), filename, start_ms))
    }

    /// The pull behind `encounter_idx` of the open log (or `filename` +
    /// `start_ms` from History) and the pulls it may be compared with.
    pub async fn compare_candidates(
        &self,
        filename: Option<String>,
        start_ms: Option<i64>,
        encounter_idx: Option<u32>,
    ) -> Result<CompareCandidates, String> {
        let (open_path, filename, start_ms) = match (filename, start_ms, encounter_idx) {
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

    /// A side's pull from its own compare dir, linked or parsed on demand
    async fn locate(&self, side: &CompareSide, which: Side) -> Result<Located<'_>, String> {
        let log = Path::new(&side.log);
        let open = {
            let session_guard = self.shared.session.read().await;
            match session_guard.as_ref() {
                Some(session) => {
                    let session = session.read().await;
                    if session.active_file.as_deref() == Some(log) {
                        let dir = session.encounters_dir().ok_or("No encounters directory")?.clone();
                        let summaries = session
                            .session_cache
                            .as_ref()
                            .map(|c| c.encounter_history.summaries().to_vec())
                            .unwrap_or_default();
                        Some((dir, summaries))
                    } else {
                        None
                    }
                }
                None => None,
            }
        };
        self.ensure_compare_pull(which, log, side.start_ms, open).await?;
        let store = self.shared.compare_logs[which as usize].locked();
        let (summary, parquet) = store
            .as_ref()
            .and_then(|c| c.pull(side.start_ms))
            .ok_or("Pull not found in its log")?;
        Ok(Located {
            ctx: &self.shared.compare_query_contexts[which as usize],
            parquet,
            summary: summary.clone(),
        })
    }

    pub async fn compare_pulls(&self, a: CompareSide, b: CompareSide, cut: CompareCut) -> Result<CompareData, String> {
        let load = |label: &'static str| {
            move |e: String| {
                warn!(error = %e, side = label, "Compare failed to load a pull");
                format!("Failed to load pull {label}: {e}")
            }
        };
        let la = self.locate(&a, Side::A).await.map_err(load("A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("B"))?;
        let ga = la.ctx.register_parquet(&la.parquet).await.map_err(load("A"))?;
        let gb = lb.ctx.register_parquet(&lb.parquet).await.map_err(load("B"))?;
        let ta = ga.query().encounter_timeline().await.map_err(load("A"))?;
        let tb = gb.query().encounter_timeline().await.map_err(load("B"))?;
        let (wa, wb) = compare_windows(&cut, &ta, &tb);
        let (da, db) = tokio::join!(side_data(&ga, ta, wa, &la.summary), side_data(&gb, tb, wb, &lb.summary));
        Ok(CompareData {
            a: da.map_err(load("A"))?,
            b: db.map_err(load("B"))?,
        })
    }
}

impl ServiceHandle {
    /// One player of each pull over the matching window of each
    pub async fn compare_players(
        &self,
        a: CompareSide,
        b: CompareSide,
        cut: CompareCut,
        player_a: String,
        player_b: String,
    ) -> Result<ComparePlayers, String> {
        let load = |label: &'static str| {
            move |e: String| {
                warn!(error = %e, side = label, "Compare failed to load a player");
                format!("Failed to load player {label}: {e}")
            }
        };
        let la = self.locate(&a, Side::A).await.map_err(load("A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("B"))?;
        let ga = la.ctx.register_parquet(&la.parquet).await.map_err(load("A"))?;
        let gb = lb.ctx.register_parquet(&lb.parquet).await.map_err(load("B"))?;
        let ta = ga.query().encounter_timeline().await.map_err(load("A"))?;
        let tb = gb.query().encounter_timeline().await.map_err(load("B"))?;
        let (wa, wb) = compare_windows(&cut, &ta, &tb);
        let (da, db) = tokio::join!(player_data(&ga, wa, &player_a), player_data(&gb, wb, &player_b));
        Ok(ComparePlayers {
            a: da.map_err(load("A"))?,
            b: db.map_err(load("B"))?,
        })
    }
}

impl ServiceHandle {
    /// Where everyone stood over both pulls: tracks only, with each player's icons
    pub async fn compare_replay(&self, a: CompareSide, b: CompareSide) -> Result<CompareReplay, String> {
        let load = |label: &'static str| {
            move |e: String| {
                warn!(error = %e, side = label, "Compare failed to load a replay");
                format!("Failed to load the replay of pull {label}: {e}")
            }
        };
        let la = self.locate(&a, Side::A).await.map_err(load("A"))?;
        let lb = self.locate(&b, Side::B).await.map_err(load("B"))?;
        let (ra, rb) = {
            let ga = la.ctx.register_parquet(&la.parquet).await.map_err(load("A"))?;
            let gb = lb.ctx.register_parquet(&lb.parquet).await.map_err(load("B"))?;
            let (qa, qb) = (ga.query(), gb.query());
            tokio::join!(qa.replay(), qb.replay())
        };
        let (mut ra, mut rb) = (ra.map_err(load("A"))?, rb.map_err(load("B"))?);
        // The definition's bosses too, as the Replay tab marks them; both pulls are the same boss
        let boss_ids: Vec<i64> = {
            let session_guard = self.shared.session.read().await;
            match session_guard.as_ref() {
                Some(session) => {
                    let session = session.read().await;
                    la.summary
                        .boss_name
                        .as_ref()
                        .and_then(|name| {
                            session
                                .load_area_definitions(la.summary.area_id)?
                                .into_iter()
                                .find(|b| &b.name == name)
                        })
                        .map(|boss| boss.boss_npc_ids().collect())
                        .unwrap_or_default()
                }
                None => Vec::new(),
            }
        };
        for (data, summary) in [(&mut ra, &la.summary), (&mut rb, &lb.summary)] {
            apply_replay_icons(data, summary);
            for entity in data.entities.iter_mut().filter(|e| e.kind == ReplayEntityKind::Npc) {
                entity.is_boss |= boss_ids.contains(&entity.class_id);
            }
            // Only the map is shown: casts and effects stay behind
            data.activations.clear();
            data.casts.clear();
            data.effects.clear();
        }
        Ok(CompareReplay { a: ra, b: rb })
    }
}

/// Running totals of every metric with a line over `w`: the players summed,
/// or only `player`
async fn running_lines(
    q: &baras_core::query::EncounterQuery<'_>,
    w: &TimeRange,
    player: Option<&str>,
) -> Result<CompareLines, String> {
    let line = async |metric| {
        let group = q.group_over_time(BUCKET_MS, metric, Some(w), player).await?;
        Ok::<_, String>(raid_running(&group, w))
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

/// Everything the player view shows for one side, over its window only
async fn player_data(
    guard: &QueryContextGuard<'_>,
    window: Option<TimeRange>,
    name: &str,
) -> Result<ComparePlayerSide, String> {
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

/// Players' summed value as a running total: 0 at the window's start, then
/// one point at each bucket's end (the last at the window's end). The chart
/// reads the running rate and the lead between the pulls off it.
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

/// Deaths inside the pull's combat: run-back deaths and the grace after exit
/// combat are not part of it
fn in_pull(mut deaths: Vec<PlayerDeath>, duration_secs: f32) -> Vec<PlayerDeath> {
    deaths.retain(|d| (0.0..=duration_secs).contains(&d.death_time_secs));
    deaths
}

/// Everything the Numbers tab shows for one side, over its window only
async fn side_data(
    guard: &QueryContextGuard<'_>,
    timeline: EncounterTimeline,
    window: Option<TimeRange>,
    summary: &EncounterSummary,
) -> Result<CompareSideData, String> {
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
    // What killed each player inside the window: the recap's killing blow
    let inside = |d: &PlayerDeath| (w.start..=w.end).contains(&d.death_time_secs);
    let asked: Vec<(&str, f32)> = deaths
        .iter()
        .filter(|d| inside(d))
        .map(|d| (d.name.as_str(), d.death_time_secs))
        .collect();
    let pull = RecapPull {
        end: Some(timeline.duration_secs),
        ..super::handler::recap_pull(summary)
    };
    let blows = q.query_killing_blows(&asked, pull).await.unwrap_or_default();
    for (d, (kb, stuck)) in deaths.iter_mut().filter(|d| inside(d)).zip(blows) {
        d.killed_by = kb
            .map(|k| k.ability_name)
            .or_else(|| stuck.map(|s| s.label().to_string()));
    }
    let secs = Some(w.end - w.start);
    let mut players = q.query_raid_overview(Some(&w), secs, false).await?;
    enrich_overview(&mut players, &discipline_map(summary));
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

/// Each player's item rating logged at the pull's start
fn item_ratings_of(summary: &EncounterSummary) -> HashMap<String, u16> {
    summary
        .player_metrics
        .iter()
        .filter_map(|p| Some((p.name.clone(), p.item_rating?)))
        .collect()
}

/// The summary's challenges with what their definitions show, as the
/// challenge overlay does
fn challenges_of(summary: &EncounterSummary) -> Vec<CompareChallenge> {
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
            neutral: challenge_is_neutral(&c.metric),
            shows: match (c.columns.contains("Total"), c.columns.contains("PerSecond")) {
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
        let summary = EncounterSummary {
            challenges: vec![baras_core::encounter::summary::ChallengeSummary {
                name: "Expulsion".into(),
                metric: "DamageTaken".into(),
                total_value: 10,
                event_count: 1,
                duration_secs: 10.0,
                per_second: None,
                by_player: vec![],
                columns: "TotalOnly".into(),
                color: None,
                occurrences: vec![],
                personal_best: true,
                parsely: None,
            }],
            ..Default::default()
        };
        assert!(challenges_of(&summary)[0].neutral);
    }

    #[test]
    fn a_total_and_rate_challenge_keeps_both() {
        let summary = EncounterSummary {
            challenges: vec![baras_core::encounter::summary::ChallengeSummary {
                name: "Burn".into(),
                metric: "Damage".into(),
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
                columns: "TotalPerSecond".into(),
                color: None,
                occurrences: vec![],
                personal_best: true,
                parsely: None,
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
