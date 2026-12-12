//! Compare: the second log of a comparison, parsed by the worker into
//! `data/compare/` and queried through its own `QueryContext`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use baras_core::EncounterSummary;
use baras_core::history::{DUMMY_GROUP, start_ms_of};
use baras_core::query::{
    DataTab, EncounterTimeline, GroupMetric, GroupTimeSeries, QueryContext, QueryContextGuard, TimeRange,
    TimeSeriesPoint,
};
use baras_types::history::{PullFilter, discipline_mirror};
use baras_types::{
    CompareCandidates, CompareCut, CompareData, ComparePlayerSide, ComparePlayers, ComparePull, CompareReplay,
    CompareSide, CompareSideData, ReplayEntityKind, compare_windows, number_pulls,
};
use tauri::Manager;
use tracing::warn;

use super::ServiceHandle;
use super::handler::{apply_replay_icons, discipline_map, enrich_overview};
use super::history;
use crate::state::{MutexExt, SharedState};

/// The log behind side B when it is not the open session
pub struct CompareLog {
    pub log: PathBuf,
    pub dir: PathBuf,
    pub encounters: Vec<EncounterSummary>,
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

/// Forget the compare log. Its files go with the next parse or data-dir clear.
pub async fn clear_compare_log(shared: &SharedState) {
    shared.compare_epoch.fetch_add(1, Ordering::SeqCst);
    shared.compare_log.locked().take();
    shared.compare_query_context.clear().await;
}

impl ServiceHandle {
    /// Parse `log` into the compare dir unless it is already the loaded compare log
    pub async fn ensure_compare_log(&self, log: &Path) -> Result<(), String> {
        // One parse at a time: a second request waits, then finds the log loaded
        let _parsing = self.shared.compare_parse.lock().await;
        if self.shared.compare_log.locked().as_ref().is_some_and(|c| c.log == log) {
            return Ok(());
        }
        // Release the old parquet before its directory is removed
        clear_compare_log(&self.shared).await;
        let epoch = self.shared.compare_epoch.load(Ordering::SeqCst);
        let root = baras_core::storage::compare_dir().map_err(|e| e.to_string())?;
        let dir = next_subdir(&root).map_err(|e| e.to_string())?;
        let definitions_dir = self
            .app_handle
            .path()
            .resolve("definitions/encounters", tauri::path::BaseDirectory::Resource)
            .ok();
        let output = history::run_worker(log, "compare", &dir, definitions_dir.as_deref()).await?;
        // The open log changed meanwhile and took the data dir with it
        if self.shared.compare_epoch.load(Ordering::SeqCst) != epoch {
            return Err("Compare log was closed".into());
        }
        *self.shared.compare_log.locked() = Some(CompareLog {
            log: log.to_path_buf(),
            dir,
            encounters: output.encounters,
        });
        Ok(())
    }
}

/// Raid DPS chart resolution
const BUCKET_MS: i64 = 5000;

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
            let mut me = numbered.iter().find(|p| same(&p.row)).cloned().unwrap_or(ComparePull {
                row: a.clone(),
                number: 1,
                of: 1,
            });
            // Index rows carry no path: `pulls` fills it per log. The open log's
            // own path is exact, so side A matches the session byte for byte
            a.path = open_path.or_else(|| me.row.path.clone());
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

    /// Side A must be in the open log; side B is served from the open log
    /// too, or from the compare log parsed on demand.
    async fn locate(&self, side: &CompareSide, is_a: bool) -> Result<Located<'_>, String> {
        let log = Path::new(&side.log);
        let in_session = {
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
        let (dir, summary) = match in_session {
            Some((dir, summaries)) => (dir, find_pull(&summaries, side.start_ms).cloned()),
            None if is_a => return Err("Pull A is not in the open log".into()),
            None => {
                self.ensure_compare_log(log).await?;
                let store = self.shared.compare_log.locked();
                let compare = store.as_ref().ok_or("Compare log was closed")?;
                (
                    compare.dir.clone(),
                    find_pull(&compare.encounters, side.start_ms).cloned(),
                )
            }
        };
        let summary = summary.ok_or("Pull not found in its log")?;
        let parquet = dir.join(baras_core::storage::encounter_filename(summary.encounter_id as u32));
        if !parquet.exists() {
            return Err(format!("Encounter file not found: {parquet:?}"));
        }
        // B always uses the second context, so both sides stay registered at once
        let ctx = if is_a {
            &self.shared.query_context
        } else {
            &self.shared.compare_query_context
        };
        Ok(Located { ctx, parquet, summary })
    }

    pub async fn compare_pulls(&self, a: CompareSide, b: CompareSide, cut: CompareCut) -> Result<CompareData, String> {
        let load = |label: &'static str| {
            move |e: String| {
                warn!(error = %e, side = label, "Compare failed to load a pull");
                format!("Failed to load pull {label}")
            }
        };
        let la = self.locate(&a, true).await.map_err(load("A"))?;
        let lb = self.locate(&b, false).await.map_err(load("B"))?;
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
                format!("Failed to load player {label}")
            }
        };
        let la = self.locate(&a, true).await.map_err(load("A"))?;
        let lb = self.locate(&b, false).await.map_err(load("B"))?;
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
                format!("Failed to load the replay of pull {label}")
            }
        };
        let la = self.locate(&a, true).await.map_err(load("A"))?;
        let lb = self.locate(&b, false).await.map_err(load("B"))?;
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
    let mut lines = Vec::with_capacity(3);
    let mut tables = Vec::with_capacity(3);
    for (metric, tab) in [
        (GroupMetric::Damage, DataTab::Damage),
        (GroupMetric::Healing, DataTab::Healing),
        (GroupMetric::DamageTaken, DataTab::DamageTaken),
    ] {
        let mut group = q.group_over_time(BUCKET_MS, metric, Some(&w)).await?;
        group.series.retain(|(n, _)| n == name);
        lines.push(raid_per_second(&group, &w));
        tables.push(
            q.query_breakdown(tab, Some(name), None, Some(&w), None, None, secs)
                .await?,
        );
    }
    let casts = q.query_player_casts(name, &w).await?;
    let (Ok([damage, healing, taken]), Ok([damage_abilities, healing_abilities, taken_abilities])) =
        (<[_; 3]>::try_from(lines), <[_; 3]>::try_from(tables))
    else {
        return Err("Failed to build the player numbers".into());
    };
    Ok(ComparePlayerSide {
        damage,
        healing,
        taken,
        damage_abilities,
        healing_abilities,
        taken_abilities,
        casts,
    })
}

/// Players' summed value per bucket as a per-second raid line. A bucket the
/// window only partly covers is divided by the covered time, and dropped
/// when under half is covered, so the line never dives at a cut.
fn raid_per_second(group: &GroupTimeSeries, w: &TimeRange) -> Vec<TimeSeriesPoint> {
    let buckets = group.series.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let len = group.bucket_secs.max(1.0);
    (0..buckets)
        .filter_map(|i| {
            let start = group.start_secs + i as f64 * len;
            let covered = (start + len).min(w.end as f64) - start.max(w.start as f64);
            (covered >= len / 2.0).then(|| TimeSeriesPoint {
                bucket_start_ms: (start * 1000.0) as i64,
                total_value: group.series.iter().filter_map(|(_, v)| v.get(i)).sum::<f64>() / covered,
            })
        })
        .collect()
}

/// Everything the Numbers tab shows for one side, over its window only
async fn side_data(
    guard: &QueryContextGuard<'_>,
    timeline: EncounterTimeline,
    window: Option<TimeRange>,
    summary: &EncounterSummary,
) -> Result<CompareSideData, String> {
    let Some(w) = window else {
        return Ok(CompareSideData {
            timeline,
            window,
            players: Vec::new(),
            raid_damage: Vec::new(),
            raid_healing: Vec::new(),
            raid_taken: Vec::new(),
            taken_by_ability: Vec::new(),
            deaths: Vec::new(),
            cooldowns: Vec::new(),
            boss_casts: Vec::new(),
        });
    };
    let secs = Some(w.end - w.start);
    let q = guard.query();
    let mut players = q.query_raid_overview(Some(&w), secs, false).await?;
    enrich_overview(&mut players, &discipline_map(summary));
    let mut lines = Vec::with_capacity(3);
    for metric in [GroupMetric::Damage, GroupMetric::Healing, GroupMetric::DamageTaken] {
        lines.push(raid_per_second(
            &q.group_over_time(BUCKET_MS, metric, Some(&w)).await?,
            &w,
        ));
    }
    let [raid_damage, raid_healing, raid_taken]: [Vec<TimeSeriesPoint>; 3] =
        lines.try_into().map_err(|_| "Failed to build the raid lines")?;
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
    let mut deaths = q.query_player_deaths(false).await?;
    deaths.retain(|d| d.death_time_secs >= w.start && d.death_time_secs <= w.end);
    Ok(CompareSideData {
        timeline,
        window,
        players,
        raid_damage,
        raid_healing,
        raid_taken,
        taken_by_ability,
        deaths,
        cooldowns,
        boss_casts,
    })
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
}

#[cfg(test)]
mod raid_line_tests {
    use super::*;

    #[test]
    fn raid_line_sums_players_and_divides_by_bucket_length() {
        let group = GroupTimeSeries {
            start_secs: 10.0,
            bucket_secs: 5.0,
            series: vec![("A".into(), vec![50.0, 100.0]), ("B".into(), vec![25.0])],
        };
        let line = raid_per_second(&group, &TimeRange { start: 10.0, end: 20.0 });
        assert_eq!(line.len(), 2);
        assert_eq!((line[0].bucket_start_ms, line[0].total_value), (10_000, 15.0));
        assert_eq!((line[1].bucket_start_ms, line[1].total_value), (15_000, 20.0));
    }

    #[test]
    fn a_partly_covered_last_bucket_is_scaled_or_dropped_never_a_dive() {
        let group = GroupTimeSeries {
            start_secs: 10.0,
            bucket_secs: 5.0,
            series: vec![("A".into(), vec![50.0, 30.0])],
        };
        // 3 of 5 seconds covered: 30 over 3 seconds
        let line = raid_per_second(&group, &TimeRange { start: 10.0, end: 18.0 });
        assert_eq!(line.iter().map(|p| p.total_value).collect::<Vec<_>>(), vec![10.0, 10.0]);
        // 2 of 5 seconds covered: too little to trust
        let line = raid_per_second(&group, &TimeRange { start: 10.0, end: 17.0 });
        assert_eq!(line.iter().map(|p| p.total_value).collect::<Vec<_>>(), vec![10.0]);
    }
}
