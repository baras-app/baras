//! Operation runs derived from recorded pulls: the pulls made in one server
//! instance of an area, split after the final boss dies. Nothing is stored;
//! runs are rebuilt from `PullRow`s and `InstanceVisit`s on every query.

mod lineage;
mod recap;
mod summary;
#[cfg(test)]
mod tests;

use hashbrown::HashMap;

use baras_types::history::{InstanceVisit, PullRow, RunMeta, RunSummary, TimerStart};

use super::catalog::AreaCatalog;
use super::time::start_ms_of;
use summary::summarize;

pub(crate) use lineage::InstanceLineage;
pub(super) use recap::run_detail;

pub(super) fn end_ms(r: &PullRow) -> i64 {
    r.start_ms + r.duration_seconds * 1000
}

/// How long an instance may sit between two visits and still be the same
/// run. Process numbers are reused after server restarts, so counters from
/// far-apart visits prove nothing.
const MAX_VISIT_GAP_MS: i64 = 12 * 3600 * 1000;

pub(super) struct RunSource<'a> {
    pub rows: &'a [PullRow],
    pub visits: &'a [InstanceVisit],
    pub timer_starts: &'a [TimerStart],
    pub path: Option<String>,
    pub archived: bool,
    pub character: &'a str,
}

pub(super) struct BuiltRun<'a> {
    pub summary: RunSummary,
    pub rows: Vec<&'a PullRow>,
    /// Ms from the first instance entry (or the previous run's final kill in the same visit) to the final kill,
    /// else the last exit. None without visits or with a visit that never logged an exit.
    pub window: Option<(i64, i64)>,
    pub srcs: Vec<usize>,
}

struct Segment<'a> {
    src: usize,
    entered_ms: i64,
    visit: &'a InstanceVisit,
    rows: Vec<&'a PullRow>,
    character: &'a str,
}

impl Segment<'_> {
    fn leads_into(&self, later: &Segment) -> bool {
        later.entered_ms - self.entered_ms <= MAX_VISIT_GAP_MS
            && if self.visit.prefix != 0 && later.visit.prefix != 0 {
                self.visit.prefix == later.visit.prefix
            } else {
                self.src == later.src
            }
    }
}

#[derive(Default)]
struct OpenRun<'a> {
    rows: Vec<(usize, &'a PullRow)>,
    closed: bool,
    src: usize,
    facts: InstanceLineage,
    last_ms: i64,
    window_start: Option<i64>,
    left_ms: Option<i64>,
    open_exit: bool,
    kill_end: Option<i64>,
    srcs: Vec<usize>,
}

impl<'a> OpenRun<'a> {
    fn continues_into(&self, seg: &Segment) -> bool {
        if seg.visit.prefix == 0 || self.facts.prefix == 0 {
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

    fn absorb_window(&mut self, seg: &Segment) {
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

/// Visits chain while their NPC ids and boss kills say it is the same instance or lockout, across logs.
/// Logs recorded before visits existed fall back to consecutive same-area pulls.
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

    segments.retain(|s| s.visit.prefix != 0 || !s.rows.is_empty());
    segments.sort_by_key(|s| s.entered_ms);

    let mut latest: HashMap<(i64, i64), usize> = HashMap::new();
    let mut pending: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (si, seg) in segments.iter().enumerate() {
        let key = (seg.visit.area_id, seg.visit.difficulty_id);
        let open = latest
            .get(&key)
            .copied()
            .filter(|&i| !runs[i].closed && runs[i].continues_into(seg));
        if open.is_none() && seg.rows.is_empty() {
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

pub(super) fn apply_meta(run: &mut RunSummary, meta: Option<RunMeta>) {
    if let Some(m) = meta {
        run.tags = m.tags;
        run.note = m.note;
        run.hidden = m.hidden;
    }
}
