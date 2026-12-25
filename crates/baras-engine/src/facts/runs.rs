use hashbrown::HashMap;

use baras_types::history::{InstanceVisit, TimerStart};
use baras_types::{Tier, difficulty_parts};

use super::{AreaCatalog, AreaDef};
use crate::fight::FightKind;
use crate::fight::summary::FinishedFight;
use crate::game_time::GameTime;
use crate::session::InstanceLineage;

/// How long an instance may sit between two visits and still be the same
/// run. Process numbers are reused after server restarts, so counters from
/// far-apart visits prove nothing.
const MAX_VISIT_GAP_SECS: i64 = 12 * 3600;

/// One log, as far as runs care
#[derive(Debug, Clone)]
pub struct RunLog<'a> {
    pub character: &'a str,
    /// In any order. Those that are part of no run (trash, PvP, the open world) are passed over
    pub fights: Vec<RunFight<'a>>,
    /// The last one closed: see [`close_open_visit`]
    pub visits: &'a [InstanceVisit],
    /// Where the log crossed the start of a timed run
    pub run_starts: &'a [TimerStart],
}

#[derive(Debug, Clone, Copy)]
pub struct RunFight<'a> {
    pub start: GameTime,
    pub duration_secs: i64,
    pub kind: FightKind,
    pub area_id: i64,
    pub area_name: &'a str,
    /// As logged
    pub difficulty: &'a str,
    /// None for trash
    pub boss: Option<&'a str>,
    pub success: bool,
}

impl<'a> From<&'a FinishedFight> for RunFight<'a> {
    fn from(fight: &'a FinishedFight) -> Self {
        Self {
            start: fight.started_at.whole_second(),
            duration_secs: fight.duration_seconds,
            kind: fight.kind,
            area_id: fight.area_id,
            area_name: &fight.area_name,
            difficulty: fight.difficulty_name.as_deref().unwrap_or_default(),
            boss: fight.boss_name.as_deref(),
            success: fight.success,
        }
    }
}

impl RunFight<'_> {
    fn end(&self) -> GameTime {
        self.start.plus_secs(self.duration_secs)
    }

    fn is_part_of_a_run(&self) -> bool {
        matches!(self.kind, FightKind::Operation | FightKind::Flashpoint) && self.boss.is_some()
    }

    fn kills(&self, boss: &str) -> bool {
        self.success && self.boss == Some(boss)
    }

    fn kills_the_final_boss(&self, area: Option<&AreaDef>) -> bool {
        self.success && area.zip(self.boss).is_some_and(|(area, boss)| area.is_final(boss))
    }
}

/// A fight by its place in the input
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FightAt {
    pub log: usize,
    pub fight: usize,
}

/// The fights made in one server instance of an area, up to the kill of the final boss
#[derive(Debug, Clone)]
pub struct Run {
    /// In order, never empty
    pub fights: Vec<FightAt>,
    /// Every log it touches, those with only trash too
    pub logs: Vec<usize>,
    pub area_id: i64,
    /// As logged
    pub difficulty: String,
    pub tier: Option<Tier>,
    pub group_size: u8,
    /// Of the last fight
    pub ended: GameTime,
    /// From the first instance entry (or the previous run's final kill in the same visit) to the final kill,
    /// else the last exit. None without visits or with a visit that never logged an exit.
    pub in_instance: Option<(GameTime, GameTime)>,
    /// Optional encounters never count as a boss kill
    pub kills: u32,
    /// Required bosses at this difficulty; 0 when the area is unknown
    pub bosses_total: u32,
    /// Operations: every required boss killed. Flashpoints: final boss killed
    pub cleared: bool,
    pub clock: RunClock,
}

/// From the timer start line (else the first fight) to the final kill, or to the last fight's end when the run was not
/// cleared
#[derive(Debug, Clone, Copy)]
pub struct RunClock {
    pub started: GameTime,
    /// No start region was crossed (or recorded)
    pub from_first_fight: bool,
    pub elapsed_secs: i64,
    /// None when the area has no timed run at this difficulty
    pub limit_secs: Option<u32>,
    /// None when there is no limit
    pub achieved: Option<bool>,
}

impl Run {
    /// Whether a fight of one of its logs, trash too, was fought during it. False when nothing says how long it was
    pub fn holds(&self, area_id: i64, difficulty: &str, start: GameTime) -> bool {
        area_id == self.area_id
            && difficulty == self.difficulty
            && self
                .in_instance
                .is_some_and(|(entered, left)| start >= entered && start < left)
    }
}

/// A still-open last visit is closed at the last combat end (a log ending inside the instance logs no
/// exit), or at its own entry when no fight came after it.
pub fn close_open_visit(visits: &[InstanceVisit], fights: &[FinishedFight]) -> Vec<InstanceVisit> {
    let mut out = visits.to_vec();
    if let Some(last) = out.last_mut()
        && last.left.is_empty()
    {
        last.left = fights
            .iter()
            .filter_map(|fight| fight.ended_at)
            .max()
            .map(GameTime::iso)
            .filter(|end| *end >= last.entered)
            .unwrap_or_else(|| last.entered.clone());
    }
    out
}

struct Segment<'a> {
    log: usize,
    entered: GameTime,
    visit: &'a InstanceVisit,
    fights: Vec<(usize, &'a RunFight<'a>)>,
    character: &'a str,
}

impl Segment<'_> {
    fn leads_into(&self, later: &Segment) -> bool {
        later.entered.whole_secs_since(self.entered) <= MAX_VISIT_GAP_SECS
            && if self.visit.prefix != 0 && later.visit.prefix != 0 {
                self.visit.prefix == later.visit.prefix
            } else {
                self.log == later.log
            }
    }
}

#[derive(Default)]
struct OpenRun<'a> {
    fights: Vec<(FightAt, &'a RunFight<'a>)>,
    closed: bool,
    log: usize,
    /// Of the last fight's log
    character: Option<&'a str>,
    facts: InstanceLineage,
    last: Option<GameTime>,
    entered: Option<GameTime>,
    left: Option<GameTime>,
    open_exit: bool,
    kill_end: Option<GameTime>,
    logs: Vec<usize>,
}

impl<'a> OpenRun<'a> {
    fn continues_into(&self, seg: &Segment) -> bool {
        if seg.visit.prefix == 0 || self.facts.prefix == 0 {
            return seg.log == self.log;
        }
        if self
            .last
            .is_some_and(|last| seg.entered.whole_secs_since(last) > MAX_VISIT_GAP_SECS)
        {
            return false;
        }
        self.facts.continues(seg.visit, self.character == Some(seg.character))
    }

    fn absorb(&mut self, seg: &Segment) {
        self.facts.absorb(seg.visit);
        self.last = self.last.max(Some(seg.entered));
        self.log = seg.log;
        self.absorb_window(seg);
    }

    fn absorb_window(&mut self, seg: &Segment) {
        self.entered.get_or_insert(seg.entered);
        match GameTime::from_iso(&seg.visit.left) {
            Some(left) => self.left = self.left.max(Some(left)),
            None => self.open_exit = true,
        }
        self.add_log(seg.log);
    }

    fn add_log(&mut self, log: usize) {
        if !self.logs.contains(&log) {
            self.logs.push(log);
        }
    }

    fn push(&mut self, at: FightAt, character: &'a str, fight: &'a RunFight<'a>, areas: &AreaCatalog) {
        self.fights.push((at, fight));
        self.add_log(at.log);
        self.character = Some(character);
        self.last = self.last.max(Some(fight.end()));
        if fight.success {
            self.facts.record_kill(fight.kind == FightKind::Flashpoint);
        }
        self.closed = fight.kills_the_final_boss(areas.area(fight.area_id));
        if self.closed {
            self.kill_end = Some(fight.end());
        }
    }

    fn in_instance(&self) -> Option<(GameTime, GameTime)> {
        // Every saved visit has an exit from BARAS's history version 9 on; one
        // without is older history, which has no trash or totals either
        if self.open_exit {
            return None;
        }
        let start = self.entered?;
        let end = match self.kill_end {
            Some(kill) if self.closed => kill,
            _ => self.left?,
        };
        Some((start, end.max(start)))
    }

    /// `before` is the end of the last run's fights in the log this one began in
    fn finish(self, run_starts: &[TimerStart], before: Option<GameTime>, areas: &AreaCatalog) -> Run {
        let in_instance = self.in_instance();
        let first = self.fights[0].1;
        let fights = || self.fights.iter().map(|(_, fight)| *fight);
        let (tier, group_size) = difficulty_parts(first.difficulty);
        let area = areas.area(first.area_id);
        let final_kill = fights().find(|p| p.kills_the_final_boss(area));
        let ended = fights().map(RunFight::end).max().unwrap_or(first.start);
        // The in-game timed run needs every required boss down, not just the last one
        let full_clear = area.is_some_and(|a| {
            a.bosses_at(tier, group_size)
                .all(|b| fights().any(|p| p.kills(&b.name)))
        });

        let crossed = run_starts
            .iter()
            .filter(|t| t.area_id == first.area_id)
            .filter_map(|t| GameTime::from_iso(&t.time))
            .filter(|&at| at <= first.start && before.is_none_or(|b| at > b))
            .max();
        let started = crossed.unwrap_or(first.start);
        let elapsed_secs = final_kill.map_or(ended, RunFight::end).whole_secs_since(started);
        let limit_secs = area
            .and_then(|a| a.timer_at(tier, group_size))
            .and_then(|t| t.limit_secs);

        let is_optional = |p: &RunFight| area.zip(p.boss).is_some_and(|(a, boss)| a.is_optional(boss));
        Run {
            area_id: first.area_id,
            difficulty: first.difficulty.to_string(),
            tier,
            group_size,
            ended,
            in_instance,
            kills: fights().filter(|p| p.success && !is_optional(p)).count() as u32,
            bosses_total: area.map_or(0, |a| a.bosses_at(tier, group_size).count() as u32),
            // A last-boss lockout ends an operation without clearing it. Flashpoint
            // definitions list bonus bosses, so there the final kill still decides.
            cleared: final_kill.is_some() && (first.kind == FightKind::Flashpoint || full_clear),
            clock: RunClock {
                started,
                from_first_fight: crossed.is_none(),
                elapsed_secs,
                limit_secs,
                achieved: limit_secs.map(|l| full_clear && elapsed_secs <= i64::from(l)),
            },
            fights: self.fights.iter().map(|(at, _)| *at).collect(),
            logs: self.logs,
        }
    }
}

/// By their first fight. `logs` in the order they were written.
///
/// Visits chain while their NPC ids and boss kills say it is the same instance or lockout, across logs.
/// Logs recorded before visits existed fall back to consecutive same-area fights.
pub fn runs(logs: &[RunLog], areas: &AreaCatalog) -> Vec<Run> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut runs: Vec<OpenRun> = Vec::new();

    for (log, source) in logs.iter().enumerate() {
        let mut sorted: Vec<(usize, &RunFight)> = source
            .fights
            .iter()
            .enumerate()
            .filter(|(_, fight)| fight.is_part_of_a_run())
            .collect();
        sorted.sort_by_key(|(_, fight)| fight.start);
        let first = segments.len();
        segments.extend(source.visits.iter().filter_map(|visit| {
            Some(Segment {
                log,
                entered: GameTime::from_iso(&visit.entered)?,
                visit,
                fights: Vec::new(),
                character: source.character,
            })
        }));

        let mut open: Option<usize> = None;
        for (at, fight) in sorted {
            let seg = segments[first..]
                .iter_mut()
                .rev()
                .find(|s| s.entered <= fight.start && s.visit.area_id == fight.area_id);
            if let Some(seg) = seg {
                seg.fights.push((at, fight));
                continue;
            }
            let same = open.filter(|&i| {
                let f = runs[i].fights[0].1;
                !runs[i].closed
                    && f.area_id == fight.area_id
                    && f.area_name == fight.area_name
                    && f.difficulty == fight.difficulty
            });
            let run = same.unwrap_or_else(|| {
                runs.push(OpenRun {
                    log,
                    ..Default::default()
                });
                runs.len() - 1
            });
            runs[run].push(FightAt { log, fight: at }, source.character, fight, areas);
            open = Some(run);
        }
    }

    segments.retain(|s| s.visit.prefix != 0 || !s.fights.is_empty());
    segments.sort_by_key(|s| s.entered);

    let mut latest: HashMap<(i64, i64), usize> = HashMap::new();
    let mut pending: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (si, seg) in segments.iter().enumerate() {
        let key = (seg.visit.area_id, seg.visit.difficulty_id);
        let open = latest
            .get(&key)
            .copied()
            .filter(|&i| !runs[i].closed && runs[i].continues_into(seg));
        if open.is_none() && seg.fights.is_empty() {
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
        for &(at, fight) in &seg.fights {
            if runs[cur].closed {
                let entered = runs[cur].kill_end;
                runs.push(OpenRun {
                    entered,
                    ..Default::default()
                });
                cur = runs.len() - 1;
                runs[cur].absorb(seg);
            }
            let at = FightAt {
                log: seg.log,
                fight: at,
            };
            runs[cur].push(at, seg.character, fight, areas);
        }
        latest.insert(key, cur);
    }

    runs.retain(|r| !r.fights.is_empty());
    runs.sort_by_key(|r| r.fights[0].1.start);

    let mut ends: HashMap<usize, GameTime> = HashMap::new();
    runs.into_iter()
        .map(|run| {
            let log = run.fights[0].0.log;
            let before = ends.get(&log).copied();
            for (at, fight) in &run.fights {
                let end = ends.entry(at.log).or_insert(fight.end());
                *end = fight.end().max(*end);
            }
            run.finish(logs[log].run_starts, before, areas)
        })
        .collect()
}
