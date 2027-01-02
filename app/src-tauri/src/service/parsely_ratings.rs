//! Parsely rebuilds its tables once a day and stamps each with when
//! (`_meta.updated_at`). A table is final until a day after its stamp, so it
//! is downloaded once per rebuild; only when that rebuild is overdue is it
//! asked for again, at most once per `RECHECK_INTERVAL`. Nothing here may fail
//! loudly: a missing table only means no percentiles.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};
use tracing::{debug, warn};

use baras_engine::fight::metrics::PlayerMetrics;
use baras_engine::fight::summary::FinishedFight;
use baras_engine::{Engine, shown};
use baras_types::{
    Discipline, DummyParse, DummyPercentiles, EncounterRatings, RatingPercentiles, RatingSource, Role, TtkRating,
};

use super::ServiceHandle;

mod challenges;
mod tables;
use crate::commands::USER_AGENT;
use crate::state::MutexExt;
pub(super) use tables::boss_table;
use tables::{AreaTables, DUMMY_TABLE, FightTables};

const RATING_URL: &str = "https://parsely.io/api/rating";
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
/// The daily rebuild plus slack for one that runs a little late
const REBUILD_PERIOD_SECS: i64 = 24 * 60 * 60 + 30 * 60;
const RECHECK_INTERVAL_SECS: i64 = 60 * 60;
/// After the site couldn't be reached
const UNREACHABLE_PAUSE: Duration = Duration::from_secs(15 * 60);
/// A table is ~350 KB; anything far beyond that isn't one
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

// ─────────────────────────────────────────────────────────────────────────
// Table
// ─────────────────────────────────────────────────────────────────────────

/// Best percentile first. A key is `all` or a mirror pair of discipline slugs (`annihilation,watchman`).
type Thresholds = HashMap<String, Vec<f32>>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Meta {
    updated_at: String,
    counts: Counts,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Counts {
    all: u32,
    /// Per single discipline slug; mirrors are summed in `Meta::count`
    disciplines: HashMap<String, u32>,
}

impl Meta {
    fn count(&self, key: &str) -> u32 {
        key.split(',')
            .filter_map(|slug| self.counts.disciplines.get(slug))
            .sum()
    }
}

/// Lenient so API additions don't break it: unknown metrics and fields are ignored, and a metric
/// or discipline that is missing or not a number list is simply unrated.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct RatingTable {
    /// UTC day (`YYYY-MM-DD`)
    fetched: String,
    /// Unix seconds
    checked: i64,
    #[serde(deserialize_with = "lenient")]
    dps: Thresholds,
    #[serde(deserialize_with = "lenient")]
    boss_dps: Thresholds,
    #[serde(deserialize_with = "lenient")]
    hps: Thresholds,
    #[serde(deserialize_with = "lenient")]
    ehps: Thresholds,
    #[serde(deserialize_with = "lenient")]
    dtps: Thresholds,
    #[serde(deserialize_with = "lenient")]
    apm: Thresholds,
    /// Dummy parses only
    #[serde(deserialize_with = "lenient")]
    crit_percent: Thresholds,
    #[serde(deserialize_with = "lenient")]
    crit_damage_percent: Thresholds,
    /// Seconds; bosses have `all` only
    #[serde(deserialize_with = "lenient")]
    ttk: Thresholds,
    #[serde(rename = "_meta", deserialize_with = "lenient_meta")]
    meta: Meta,
}

impl RatingTable {
    fn is_empty(&self) -> bool {
        [&self.dps, &self.boss_dps, &self.hps, &self.ehps, &self.dtps, &self.apm]
            .iter()
            .all(|m| m.is_empty())
    }
}

fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Thresholds, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<HashMap<String, serde_json::Value>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((k, serde_json::from_value::<Vec<f32>>(v).ok()?)))
        .filter(|(_, v)| !v.is_empty())
        .collect())
}

impl RatingTable {
    /// The next rebuild isn't due, or we asked recently and it hadn't happened yet
    fn is_current(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        let built = chrono::DateTime::parse_from_rfc3339(&self.meta.updated_at).map_or(0, |t| t.timestamp());
        now - built < REBUILD_PERIOD_SECS || now - self.checked < RECHECK_INTERVAL_SECS
    }

    /// Parses of this discipline and its mirror
    fn discipline_count(&self, slug: &str) -> u32 {
        rating_key(&self.dps, slug).map_or(0, |key| self.meta.count(key))
    }

    fn source(&self) -> RatingSource {
        RatingSource {
            total: self.meta.counts.all,
            // `2026-11-22T06:08:14+00:00` → the day
            updated: self.meta.updated_at.split('T').next().unwrap_or_default().to_string(),
        }
    }
}

fn lenient_meta<'de, D: Deserializer<'de>>(d: D) -> Result<Meta, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

fn rating_key<'a>(thresholds: &'a Thresholds, slug: &str) -> Option<&'a str> {
    thresholds
        .keys()
        .map(String::as_str)
        .find(|key| key.split(',').any(|s| s == slug))
}

fn disc_slug(discipline: baras_types::Discipline) -> String {
    discipline.name().to_ascii_lowercase().replace(' ', "-")
}

/// 1-100; 0 when it reaches none or the discipline isn't rated
fn percentile(thresholds: &Thresholds, slug: &str, value: f32) -> u8 {
    let Some(t) = rating_key(thresholds, slug)
        .and_then(|key| thresholds.get(key))
        .filter(|_| value > 0.0)
    else {
        return 0;
    };
    // Damage taken and kill time are listed ascending (lower is better), the
    // rest descending
    let ascending = t.first() < t.last();
    let missed = t.partition_point(|&x| if ascending { x < value } else { x > value });
    // 100 entries today, one per percentile; scaled in case that changes
    ((t.len() - missed) * 100 / t.len()) as u8
}

// ─────────────────────────────────────────────────────────────────────────
// Fetching
// ─────────────────────────────────────────────────────────────────────────

enum FetchError {
    /// Offline, timeout, or a non-success status: nothing is requested until `UNREACHABLE_PAUSE` passes
    Unreachable(String),
    /// The site answered but not with a table (unknown boss, unreadable): not requested again this session
    Rejected(String),
}

/// Errors come back as HTTP 200 with this body
#[derive(Deserialize)]
struct ApiError {
    status: String,
    #[serde(default)]
    message: String,
}

async fn fetch(path: &str) -> Result<RatingTable, FetchError> {
    let unreachable = |e: reqwest::Error| FetchError::Unreachable(e.to_string());
    // One client for every table, so a prefetch reuses its connection
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(reqwest::Client::new);
    let bytes = CLIENT
        .get(format!("{RATING_URL}/{path}"))
        .header("User-Agent", USER_AGENT)
        .timeout(FETCH_TIMEOUT)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(unreachable)?
        .bytes()
        .await
        .map_err(unreachable)?;

    if bytes.len() > MAX_BODY_BYTES {
        return Err(FetchError::Rejected(format!(
            "response too large ({} bytes)",
            bytes.len()
        )));
    }
    if let Ok(e) = serde_json::from_slice::<ApiError>(&bytes)
        && e.status == "error"
    {
        return Err(FetchError::Rejected(e.message));
    }
    match serde_json::from_slice::<RatingTable>(&bytes) {
        Ok(t) if !t.is_empty() => Ok(t),
        Ok(_) => Err(FetchError::Rejected("no known metrics in response".into())),
        Err(e) => Err(FetchError::Rejected(format!("unreadable response: {e}"))),
    }
}

fn cache_file(path: &str) -> Option<PathBuf> {
    Some(
        baras_core::paths::data_dir()?
            .join("parsely_ratings")
            .join(format!("{}.json", path.replace('/', "_"))),
    )
}

/// Whatever its age; a corrupt file, or one from before the API carried `_meta`, is fetched again
fn read_cache_file(path: &str) -> Option<RatingTable> {
    let bytes = std::fs::read(cache_file(path)?).ok()?;
    serde_json::from_slice::<RatingTable>(&bytes)
        .ok()
        .filter(|t| !t.is_empty() && !t.meta.updated_at.is_empty())
}

fn write_cache_file(path: &str, table: &RatingTable) {
    let Some(file) = cache_file(path) else { return };
    // Whole file or nothing, so a crash can't leave half a table behind
    let written = serde_json::to_vec(table)
        .map_err(std::io::Error::other)
        .and_then(|json| baras_engine::atomic_write::write_atomic(&file, &json));
    // The table still serves from memory; it is fetched again next launch
    if let Err(e) = written {
        warn!(path = %shown(&file), error = %e, "Parsely ratings not cached");
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Cache
// ─────────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct CacheState {
    tables: HashMap<String, Arc<RatingTable>>,
    rejected: HashSet<String>,
    unreachable_until: Option<Instant>,
}

impl CacheState {
    fn blocked(&self, path: &str) -> bool {
        self.rejected.contains(path) || self.unreachable_until.is_some_and(|t| Instant::now() < t)
    }
}

#[derive(Default)]
pub struct RatingsCache {
    state: Mutex<CacheState>,
    /// One request at a time, so a view and a prefetch never download the
    /// same table twice and the site is never hit in parallel
    fetching: tokio::sync::Mutex<()>,
    areas: Mutex<HashMap<i64, Arc<AreaTables>>>,
}

fn today() -> String {
    chrono::Utc::now().date_naive().to_string()
}

impl RatingsCache {
    fn keep_only(&self, paths: &[String]) {
        self.state.locked().tables.retain(|p, _| paths.contains(p));
    }

    /// Never the network. A stale table is good enough only while a fresh one can't be requested.
    fn local(&self, path: &str) -> Option<Arc<RatingTable>> {
        let mut state = self.state.locked();
        let usable = |t: &RatingTable, state: &CacheState| t.is_current() || state.blocked(path);
        if let Some(t) = state.tables.get(path)
            && usable(t, &state)
        {
            return Some(Arc::clone(t));
        }
        let table = Arc::new(read_cache_file(path).filter(|t| usable(t, &state))?);
        state.tables.insert(path.to_string(), Arc::clone(&table));
        Some(table)
    }

    fn needs_download(&self, path: &str) -> bool {
        self.local(path).is_none() && !self.state.locked().blocked(path)
    }

    /// A failed download falls back to the stale file, if there is one.
    async fn get(&self, path: &str) -> Option<Arc<RatingTable>> {
        if let Some(t) = self.local(path) {
            return Some(t);
        }
        let _one_at_a_time = self.fetching.lock().await;
        // Whoever held the lock may have fetched this table, or found the site down
        if let Some(t) = self.local(path) {
            return Some(t);
        }
        if self.state.locked().blocked(path) {
            return None;
        }

        let fetched = fetch(path).await;
        let mut state = self.state.locked();
        let table = match fetched {
            Ok(mut t) => {
                t.fetched = today();
                t.checked = chrono::Utc::now().timestamp();
                state.unreachable_until = None;
                write_cache_file(path, &t);
                t
            }
            Err(e) => {
                match e {
                    FetchError::Unreachable(e) => {
                        warn!(table = path, error = %e, "Parsely ratings unreachable, asking again later");
                        state.unreachable_until = Some(Instant::now() + UNREACHABLE_PAUSE);
                    }
                    FetchError::Rejected(e) => {
                        warn!(table = path, error = %e, "Parsely has no usable ratings");
                        state.rejected.insert(path.to_string());
                    }
                }
                read_cache_file(path)?
            }
        };
        let table = Arc::new(table);
        state.tables.insert(path.to_string(), Arc::clone(&table));
        Some(table)
    }

    /// Gives up at the first failure when the site is unreachable.
    pub async fn load_set(&self, paths: Vec<String>) {
        self.keep_only(&paths);
        for path in &paths {
            if self.get(path).await.is_none() && self.state.locked().unreachable_until.is_some() {
                debug!(table = path, "Parsely ratings prefetch stopped");
                break;
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Query
// ─────────────────────────────────────────────────────────────────────────

struct TimedKill {
    path: String,
    secs: f32,
    /// Dummies are rated within the discipline, bosses against every kill
    slug: Option<String>,
}

impl ServiceHandle {
    /// Kills whose table can't be had are left out.
    pub async fn parsely_ttk_ratings(&self) -> Vec<(u64, TtkRating)> {
        // Copy what the lookup needs so the session lock isn't held over a fetch
        let kills: Vec<(u64, TimedKill)> = {
            let session_guard = self.shared.session.read().await;
            let Some(session) = session_guard.as_ref() else {
                return Vec::new();
            };
            let session = session.read().await;
            session
                .fights()
                .iter()
                .filter_map(|s| Some((s.fight_id, self.timed_kill(&session, s)?)))
                .collect()
        };

        let mut ratings = Vec::with_capacity(kills.len());
        for (id, kill) in kills {
            if let Some(rating) = self.ttk_rating(&kill).await {
                ratings.push((id, rating));
            }
        }
        ratings
    }

    pub async fn parsely_ttk_rating(&self, fight_id: u32) -> Option<TtkRating> {
        let kill = self
            .shared
            .read_session(|session| self.timed_kill(session, session.finished_fight(fight_id.into())?))
            .await??;
        self.ttk_rating(&kill).await
    }

    fn timed_kill(&self, session: &Engine, fight: &FinishedFight) -> Option<TimedKill> {
        if !fight.success || fight.partial {
            return None;
        }
        let path = self.shared.parsely_ratings.tables_of(session, fight).boss?;
        if path != DUMMY_TABLE {
            return Some(TimedKill {
                path,
                secs: fight.duration_seconds as f32,
                slug: None,
            });
        }
        let name = session.player()?.name;
        let player = fight.players.iter().find(|p| p.name == name)?;
        Some(TimedKill {
            path,
            secs: fight.duration_ms as f32 / 1000.0,
            slug: Some(disc_slug(player.discipline?)),
        })
    }

    async fn ttk_rating(&self, kill: &TimedKill) -> Option<TtkRating> {
        let table = self.shared.parsely_ratings.get(&kill.path).await?;
        let pct = percentile(&table.ttk, kill.slug.as_deref().unwrap_or("all"), kill.secs);
        let mut source = table.source();
        source.total = match &kill.slug {
            Some(slug) => table.discipline_count(slug),
            // `_meta` counts player parses, one per player per kill; the
            // path ends in the group size (`sparky/hm/16`)
            None => {
                let size = kill.path.rsplit('/').next().and_then(|s| s.parse().ok()).unwrap_or(1);
                source.total.div_ceil(size.max(1))
            }
        };
        (pct > 0).then_some(TtkRating { pct, source })
    }

    pub(super) async fn rate_dummy_rows(&self, rows: &mut [baras_types::history::DummyRow]) {
        if rows.is_empty() {
            return;
        }
        let Some(table) = self.shared.parsely_ratings.get(DUMMY_TABLE).await else {
            return;
        };
        let live = baras_types::history::PATCHES.last().map(|(_, v)| *v);
        for row in rows.iter_mut().filter(|r| Some(r.game_version.as_str()) == live) {
            row.dps_pct = row
                .discipline
                .as_deref()
                .and_then(baras_types::Discipline::from_name)
                .map(|d| percentile(&table.dps, &disc_slug(d), row.dps as f32))
                .filter(|pct| *pct > 0);
        }
    }

    pub(super) async fn dummy_percentiles(
        &self,
        path: &str,
        discipline: baras_types::Discipline,
        parse: &DummyParse,
    ) -> Option<DummyPercentiles> {
        let table = self.shared.parsely_ratings.get(path).await?;
        let slug = disc_slug(discipline);
        let rate = |t: &Thresholds, v: f32| percentile(t, &slug, v);
        // TEMPORARY: Parsely's crit % counts off-hand misses/dodges as hits, ours
        // counts landed hits only, so dual-wield crit percentiles would be inflated.
        // 0 = not shown.
        use baras_types::Class;
        let dual_wield = matches!(
            discipline.class(),
            Class::Mercenary | Class::Gunslinger | Class::Marauder | Class::Sentinel
        );
        Some(DummyPercentiles {
            dps: rate(&table.dps, parse.dps as f32),
            crit: if dual_wield {
                0
            } else {
                rate(&table.crit_percent, parse.crit_pct)
            },
            crit_damage: rate(&table.crit_damage_percent, parse.crit_damage_pct),
            apm: rate(&table.apm, parse.apm),
            ttk: rate(&table.ttk, parse.duration_secs),
            count: table.discipline_count(&slug),
            source: table.source(),
        })
    }

    /// Healing is rated for healers only. With `local_only` the network is never touched and None
    /// means the boss table has to be downloaded first.
    pub async fn parsely_percentiles(&self, fight_id: u32, local_only: bool) -> Option<EncounterRatings> {
        // Copy what the lookup needs so the session lock isn't held over a fetch
        let (tables, area_paths, players) = {
            let session_guard = self.shared.session.read().await;
            let session = session_guard.as_ref()?.read().await;
            let fight = session.finished_fight(fight_id.into())?;
            if !challenges::is_rated(fight) {
                return Some(EncounterRatings::default());
            }
            let tables_of = |fight| self.shared.parsely_ratings.tables_of(&session, fight);
            // Every rated boss and challenge in this area, so tabbing between them stays in memory
            let mut area_paths: Vec<String> = session
                .fights()
                .iter()
                .filter(|f| f.area_id == fight.area_id)
                .flat_map(|f| tables_of(f).paths().cloned().collect::<Vec<_>>())
                .collect();
            area_paths.sort_unstable();
            area_paths.dedup();
            (tables_of(fight), area_paths, fight.players.clone())
        };
        let FightTables {
            boss: path,
            challenges: rated_challenges,
        } = tables;

        let cache = &self.shared.parsely_ratings;
        if local_only {
            cache.keep_only(&area_paths);
            // A challenge table still to download makes the whole answer wait for it
            let mut challenge_paths = rated_challenges.iter().flat_map(|c| c.paths());
            if challenge_paths.any(|p| cache.needs_download(p)) {
                return None;
            }
        } else {
            let shared = Arc::clone(&self.shared);
            tokio::spawn(async move { shared.parsely_ratings.load_set(area_paths).await });
        }
        let table = |path: String| async move {
            if local_only {
                cache.local(&path)
            } else {
                cache.get(&path).await
            }
        };

        let disciplines: HashMap<String, Discipline> = players
            .iter()
            .filter_map(|pm| Some((pm.name.clone(), pm.discipline?)))
            .collect();
        let mut challenge_ratings = HashMap::with_capacity(rated_challenges.len());
        for rated in rated_challenges {
            let c = rated.challenge;
            let single = table(rated.single).await;
            let total = match rated.total {
                Some(path) => table(path).await,
                None => None,
            };
            challenge_ratings.insert(
                c.name.clone(),
                challenges::rate_challenge(&c, &disciplines, single.as_deref(), total.as_deref()),
            );
        }

        let mut ratings = match path {
            None => EncounterRatings::default(),
            Some(path) => match table(path).await {
                Some(t) => boss_ratings(&t, players),
                None if local_only => return None,
                None => EncounterRatings {
                    unavailable: true,
                    ..Default::default()
                },
            },
        };
        ratings.challenges = challenge_ratings;
        Some(ratings)
    }
}

fn boss_ratings(table: &RatingTable, players: Vec<PlayerMetrics>) -> EncounterRatings {
    EncounterRatings {
        stale_as_of: (!table.is_current()).then(|| table.fetched.clone()),
        unavailable: false,
        source: table.source(),
        players: players
            .into_iter()
            .filter_map(|pm| {
                let disc = pm.discipline?;
                let slug = disc_slug(disc);
                let rate = |t: &Thresholds, v: f32| percentile(t, &slug, v);
                let healer = disc.role() == Role::Healer;
                let count = table.discipline_count(&slug);
                Some((
                    pm.name,
                    RatingPercentiles {
                        dps: rate(&table.dps, pm.dps as f32),
                        boss_dps: rate(&table.boss_dps, pm.bossdps as f32),
                        hps: if healer { rate(&table.hps, pm.hps as f32) } else { 0 },
                        ehps: if healer { rate(&table.ehps, pm.ehps as f32) } else { 0 },
                        dtps: rate(&table.dtps, pm.dtps as f32),
                        apm: rate(&table.apm, pm.apm),
                        count,
                    },
                ))
            })
            .collect(),
        challenges: HashMap::new(),
    }
}
