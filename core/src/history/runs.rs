//! Operation runs derived from recorded pulls: the pulls made in one server
//! instance of an area, split after the final boss dies. Nothing is stored;
//! runs are rebuilt from `PullRow`s and `InstanceVisit`s on every query.

use hashbrown::HashMap;

use baras_types::history::{
    InstanceVisit, PullFilter, PullRow, RunMeta, RunSummary, RunTimer, TimerStart, difficulty_parts, keeps,
};

use super::catalog::AreaCatalog;
use super::lineage::InstanceLineage;
use super::record::start_ms_of;

pub(super) fn iso_of(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default()
}

pub(super) fn end_ms(r: &PullRow) -> i64 {
    r.start_ms + r.duration_seconds * 1000
}

/// How long an instance may sit between two visits and still be the same
/// run. Process numbers are reused after server restarts, so counters from
/// far-apart visits prove nothing.
const MAX_VISIT_GAP_MS: i64 = 12 * 3600 * 1000;

/// One log's contribution to run building.
pub(super) struct RunSource<'a> {
    pub rows: &'a [PullRow],
    pub visits: &'a [InstanceVisit],
    pub timer_starts: &'a [TimerStart],
    pub path: Option<String>,
    pub archived: bool,
    /// The log's character, for visits that carry no pulls of their own
    pub character: &'a str,
}

pub(super) struct BuiltRun<'a> {
    pub summary: RunSummary,
    /// Chronological; may span logs (disconnects, character swaps)
    pub rows: Vec<&'a PullRow>,
    /// Milliseconds from the first instance entry (or the previous run's
    /// final kill in the same visit) to the final kill, else the last exit.
    /// None for runs without visits or with a visit that never logged an exit.
    pub window: Option<(i64, i64)>,
    /// Every source whose visits or pulls the run covers
    pub srcs: Vec<usize>,
}

/// One instanced visit of one log with the pulls made during it.
struct Segment<'a> {
    src: usize,
    entered_ms: i64,
    visit: &'a InstanceVisit,
    rows: Vec<&'a PullRow>,
    /// The log's character: a visit without pulls names no one itself
    character: &'a str,
}

impl Segment<'_> {
    /// A visit without pulls before `later` that was the same instance:
    /// the same server process, or the same log when either saw no NPC
    fn leads_into(&self, later: &Segment) -> bool {
        later.entered_ms - self.entered_ms <= MAX_VISIT_GAP_MS
            && if self.visit.prefix != 0 && later.visit.prefix != 0 {
                self.visit.prefix == later.visit.prefix
            } else {
                self.src == later.src
            }
    }
}

/// A run being assembled, with what its visits say about the instance.
#[derive(Default)]
struct OpenRun<'a> {
    rows: Vec<(usize, &'a PullRow)>,
    /// Final boss killed: later pulls start a new run
    closed: bool,
    src: usize,
    facts: InstanceLineage,
    last_ms: i64,
    window_start: Option<i64>,
    /// Latest exit of the absorbed visits
    left_ms: Option<i64>,
    /// An absorbed visit has no recorded exit
    open_exit: bool,
    /// End of the final kill that closed the run
    kill_end: Option<i64>,
    srcs: Vec<usize>,
}

impl<'a> OpenRun<'a> {
    /// Whether `seg` is another visit of this run.
    fn continues_into(&self, seg: &Segment) -> bool {
        if seg.visit.prefix == 0 || self.facts.prefix == 0 {
            // No NPC seen on one side: nothing to compare, so a log's
            // consecutive visits stay together as they always have
            return seg.src == self.src;
        }
        if seg.entered_ms - self.last_ms > MAX_VISIT_GAP_MS {
            return false;
        }
        let character = self.rows.last().map(|(_, r)| r.character.as_str());
        let theirs = seg.rows.first().map_or(seg.character, |r| r.character.as_str());
        self.facts.continues(seg.visit, Some(theirs) == character)
    }

    fn absorb(&mut self, seg: &Segment) {
        self.facts.absorb(seg.visit);
        self.last_ms = self.last_ms.max(seg.entered_ms);
        self.src = seg.src;
        self.absorb_window(seg);
    }

    /// Count a visit's time and trash toward the run without letting it
    /// decide which instance the run is
    fn absorb_window(&mut self, seg: &Segment) {
        // Claimed visits come first, and a run opened at a final kill keeps that start
        self.window_start.get_or_insert(seg.entered_ms);
        match start_ms_of(&seg.visit.left) {
            Some(l) => self.left_ms = self.left_ms.max(Some(l)),
            None => self.open_exit = true,
        }
        self.add_src(seg.src);
    }

    fn add_src(&mut self, src: usize) {
        if !self.srcs.contains(&src) {
            self.srcs.push(src);
        }
    }

    fn push(&mut self, src: usize, r: &'a PullRow, catalog: &AreaCatalog) {
        self.rows.push((src, r));
        self.add_src(src);
        self.last_ms = self.last_ms.max(end_ms(r));
        if r.success {
            self.facts.record_kill(r.is_flashpoint);
        }
        self.closed = is_final_kill(r, catalog);
        if self.closed {
            self.kill_end = Some(end_ms(r));
        }
    }

    fn window(&self) -> Option<(i64, i64)> {
        // Every saved visit has an exit from history version 9 on; one
        // without is older history, which has no trash or totals either
        if self.open_exit {
            return None;
        }
        let start = self.window_start?;
        let end = match self.kill_end {
            Some(k) if self.closed => k,
            _ => self.left_ms?,
        };
        Some((start, end.max(start)))
    }
}

fn is_final_kill(r: &PullRow, catalog: &AreaCatalog) -> bool {
    r.success && catalog.area(r.area_id).is_some_and(|a| a.is_final(&r.boss))
}

/// Every run across `sources`, chronological. Visits chain into one run
/// while their NPC ids and boss kills say it is the same instance or lockout
/// (see `OpenRun::continues_into`), across logs when it is. Logs recorded
/// before visits existed fall back to consecutive same-area pulls.
pub(super) fn build_runs<'a>(sources: &[RunSource<'a>], catalog: &AreaCatalog) -> Vec<BuiltRun<'a>> {
    let mut segments: Vec<Segment<'a>> = Vec::new();
    let mut runs: Vec<OpenRun<'a>> = Vec::new();

    for (src, source) in sources.iter().enumerate() {
        let mut sorted: Vec<&PullRow> = source
            .rows
            .iter()
            .filter(|r| r.is_operation || r.is_flashpoint)
            .collect();
        sorted.sort_by_key(|r| r.start_ms);
        let first = segments.len();
        segments.extend(source.visits.iter().filter_map(|visit| {
            Some(Segment {
                src,
                entered_ms: start_ms_of(&visit.entered)?,
                visit,
                rows: Vec::new(),
                character: source.character,
            })
        }));

        // Pulls outside any recorded visit: the pre-visit grouping
        let mut closed = true;
        let mut legacy: Option<usize> = None;
        for r in sorted {
            let seg = segments[first..]
                .iter_mut()
                .rev()
                .find(|s| s.entered_ms <= r.start_ms && s.visit.area_id == r.area_id);
            if let Some(seg) = seg {
                seg.rows.push(r);
                continue;
            }
            let same = legacy.is_some_and(|i| {
                let f = runs[i].rows[0].1;
                f.area_id == r.area_id && f.operation == r.operation && f.difficulty == r.difficulty
            });
            if closed || !same {
                runs.push(OpenRun {
                    src,
                    ..Default::default()
                });
                legacy = Some(runs.len() - 1);
            }
            runs[legacy.unwrap()].push(src, r, catalog);
            closed = runs[legacy.unwrap()].closed;
        }
    }

    // A visit without pulls only matters for what its NPC ids prove
    segments.retain(|s| s.visit.prefix != 0 || !s.rows.is_empty());
    segments.sort_by_key(|s| s.entered_ms);

    let mut latest: HashMap<(i64, i64), usize> = HashMap::new();
    // Visits without pulls waiting for the run they lead into (trash before
    // the first boss, a trip to the fleet, a relog)
    let mut pending: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (si, seg) in segments.iter().enumerate() {
        let key = (seg.visit.area_id, seg.visit.difficulty_id);
        let open = latest
            .get(&key)
            .copied()
            .filter(|&i| !runs[i].closed && runs[i].continues_into(seg));
        if open.is_none() && seg.rows.is_empty() {
            // Nothing ties this visit to a run yet; the next one may claim it
            pending.entry(key).or_default().push(si);
            continue;
        }
        let mut cur = open.unwrap_or_else(|| {
            runs.push(OpenRun::default());
            runs.len() - 1
        });
        for p in pending.remove(&key).unwrap_or_default() {
            if open.is_none() && segments[p].leads_into(seg) {
                runs[cur].absorb_window(&segments[p]);
            }
        }
        runs[cur].absorb(seg);
        for r in &seg.rows {
            if runs[cur].closed {
                // The next lockout in the same visit starts at the final kill
                let start = runs[cur].kill_end;
                runs.push(OpenRun {
                    window_start: start,
                    ..Default::default()
                });
                cur = runs.len() - 1;
                runs[cur].absorb(seg);
            }
            runs[cur].push(seg.src, r, catalog);
        }
        latest.insert(key, cur);
    }

    runs.retain(|r| !r.rows.is_empty());
    runs.sort_by_key(|r| r.rows[0].1.start_ms);

    // The clock start must fall after the previous run of the same log
    let mut prev_end: HashMap<usize, i64> = HashMap::new();
    runs.into_iter()
        .map(|run| {
            let source = &sources[run.rows[0].0];
            let rows: Vec<&PullRow> = run.rows.iter().map(|(_, r)| *r).collect();
            let window = run.window();
            let mut summary = summarize(
                &rows,
                window,
                prev_end.get(&run.rows[0].0).copied(),
                source.timer_starts,
                source.path.as_deref(),
                catalog,
            );
            summary.archived = source.archived;
            for (src, r) in &run.rows {
                let e = prev_end.entry(*src).or_insert(i64::MIN);
                *e = (*e).max(end_ms(r));
            }
            BuiltRun {
                summary,
                rows,
                window,
                srcs: run.srcs,
            }
        })
        .collect()
}

fn summarize(
    g: &[&PullRow],
    window: Option<(i64, i64)>,
    prev_end: Option<i64>,
    timer_starts: &[TimerStart],
    path: Option<&str>,
    catalog: &AreaCatalog,
) -> RunSummary {
    let first = g[0];
    let (tier, size) = difficulty_parts(&first.difficulty);
    let tier_key = tier.to_lowercase();
    let def = catalog.area(first.area_id);
    let final_kill = g.iter().find(|r| r.success && def.is_some_and(|a| a.is_final(&r.boss)));
    let last_end = g.iter().map(|r| end_ms(r)).max().unwrap_or(first.start_ms);
    // The in-game timed run needs every required boss down, not just the last one
    let full_clear = def.is_some_and(|a| {
        a.bosses_at(&tier_key, size)
            .all(|b| g.iter().any(|r| r.success && r.boss == b.name))
    });

    // Every run gets a clock: from the timer start line (else the first pull)
    // to the final kill, or to the last pull's end when the run was not cleared
    let start = timer_starts
        .iter()
        .filter(|t| t.area_id == first.area_id)
        .filter_map(|t| start_ms_of(&t.time))
        .filter(|&ms| ms <= first.start_ms && prev_end.is_none_or(|p| ms > p))
        .max();
    let started = start.unwrap_or(first.start_ms);
    let elapsed_secs = (final_kill.map_or(last_end, |k| end_ms(k)) - started) / 1000;
    let limit_secs = def.and_then(|a| a.timer_at(&tier_key, size)).and_then(|r| r.limit_secs);
    let timer = RunTimer {
        started: iso_of(started),
        from_first_pull: start.is_none(),
        elapsed_secs,
        limit_secs,
        achieved: limit_secs.map(|l| full_clear && elapsed_secs <= i64::from(l)),
    };

    let played = g.iter().find(|r| r.discipline.is_some()).unwrap_or(&first);
    RunSummary {
        filename: first.filename.clone(),
        path: path.map(str::to_string),
        archived: false,
        start_ms: first.start_ms,
        character: first.character.clone(),
        discipline: played.discipline.clone(),
        discipline_icon: played.discipline_icon.clone(),
        role: played.role.clone(),
        role_icon: played.role_icon.clone(),
        server: first.server.clone(),
        game_version: first.game_version.clone(),
        operation: def.map_or_else(|| first.operation.clone(), |a| a.name.clone()),
        area_id: first.area_id,
        is_flashpoint: first.is_flashpoint,
        is_uprising: def.is_some_and(|a| a.area_type == crate::dsl::AreaType::Uprising),
        difficulty: first.difficulty.clone(),
        tier: tier.to_string(),
        group_size: size,
        started: first.timestamp.clone(),
        ended: iso_of(last_end),
        pulls: g.len() as u32,
        // Matches `bosses_total`: optional encounters never count as a boss kill
        kills: g
            .iter()
            .filter(|r| r.success && !def.is_some_and(|a| a.is_optional(&r.boss)))
            .count() as u32,
        bosses_total: def.map_or(0, |a| a.bosses_at(&tier_key, size).count() as u32),
        // A last-boss lockout ends an operation without clearing it. Flashpoint
        // definitions list bonus bosses, so there the final kill still decides.
        cleared: final_kill.is_some() && (first.is_flashpoint || full_clear),
        deaths: g.iter().map(|r| u32::from(r.deaths)).sum(),
        my_deaths: g.iter().map(|r| u32::from(r.my_deaths)).sum(),
        pull_secs: g.iter().map(|r| r.duration_seconds).sum(),
        span_secs: (last_end - first.start_ms) / 1000,
        instance_secs: window.map(|(a, b)| (b - a) / 1000),
        timer,
        tags: Vec::new(),
        note: String::new(),
        hidden: false,
    }
}

/// Toolbar filter applied to a run: role and discipline are the ones the
/// logging character played; "kills only" means cleared runs; group size
/// is an operations thing.
pub(super) fn run_matches(run: &RunSummary, f: &PullFilter) -> bool {
    let day = run.started.get(..10).unwrap_or(&run.started);
    keeps(&f.characters, &run.character)
        && (f.role.is_empty() || run.role.as_deref() == Some(f.role.as_str()))
        && (f.disciplines.is_empty() || run.discipline.as_ref().is_some_and(|d| f.disciplines.contains(d)))
        && (f.flashpoints || !run.is_flashpoint)
        && (f.tier.is_empty() || run.tier == f.tier)
        && (f.group_size.is_empty() || run.is_flashpoint || run.group_size.to_string() == f.group_size)
        && (!f.kills_only || run.cleared)
        && (!f.timed_only || run.timer.achieved == Some(true))
        && (f.show_hidden || !run.hidden)
        && (f.tags.is_empty() || f.tags.iter().any(|t| run.tags.contains(t)))
        && keeps(&f.servers, &run.server)
        && keeps(&f.game_versions, &run.game_version)
        && (f.date_from.is_empty() || day >= f.date_from.as_str())
        && (f.date_to.is_empty() || day <= f.date_to.as_str())
}

pub(super) fn apply_meta(run: &mut RunSummary, meta: Option<RunMeta>) {
    if let Some(m) = meta {
        run.tags = m.tags;
        run.note = m.note;
        run.hidden = m.hidden;
    }
}
