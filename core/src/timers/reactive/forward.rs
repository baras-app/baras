//! Forward play: from the next free moment, the highest-priority ready ability takes the turn, turn
//! after turn, until the predicted one does. Used only where that order is certain (`ordered`) and
//! only for NPCs whose model turns it on. Bounded in turns and seconds ahead.

use super::super::data::HpOp;
use super::{DEFAULT_LOCKOUT, IMPOSSIBLE, NpcModel, Prediction, Step, allowed, hold, is_off_gcd};

/// One ability on the priority board, in model seconds
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoardRow {
    pub id: i64,
    /// The ability raiders know it as: itself, or for a nameless cast the scripted one a rule readies
    /// after it (XR-53's immobilize shows as Hungering Bite)
    pub shown: i64,
    pub prio: i32,
    /// When its cooldown ends: fixed at its cast, never moves. Infinite = not usable in this stage
    pub off_cooldown: f64,
    /// When the boss could pick it: also after any lockout tag a cast put on (a no-casts window)
    pub free: f64,
    /// How long its cast keeps the boss busy
    pub hold: f64,
    pub last: Option<f64>,
    /// Castable in the current phase
    pub usable: bool,
}

/// The boss's current turn (id, start, end of its hold) and its priority board
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Board {
    pub turn: Option<(i64, f64, f64)>,
    pub rows: Vec<BoardRow>,
    /// The current turn's cast failed (canceled, interrupted): no cooldown started, it comes back on retry
    pub failed: bool,
}

/// Rows are rotation abilities: shorter cooldowns are filler-like (always ready), longer ones are
/// once-a-phase casts (Huntmaster's Fortress, Holotraverse)
const ROW_CD: std::ops::Range<f64> = 10.0..300.0;

/// An ability this close to ready at a free moment goes (0 and 0.25 score worse in the sim)
const READY_EPS: f64 = 0.1;
const MAX_TURNS: usize = 96;
/// A lower-priority turn this close before the predicted ability is ready is a near tie: the NPC's
/// turns drift late, so the predicted one may win the slot. Its bar takes that earlier moment (a later
/// cast holds it at zero as "~0"; a bar never jumps down). One boss GCD
const NEAR_TIE: f64 = 1.5;
const MAX_AHEAD: f64 = 180.0;

pub(super) struct Forward {
    /// Abilities that take turns, highest priority first: pushers without a health test or with a
    /// below-X% one (Grob'thok's Reinforcements and Mining Droid), and
    /// cooldown-free abilities paced by a mode the log shows (Karagga's droid spawns)
    actors: Vec<usize>,
    /// Per ability: the turns up to it can be played forward
    ordered: Vec<bool>,
    /// Per ability: a cast rule with a stage step fires on it, so nothing is known past its cast
    moves_stage: Vec<bool>,
    /// Per ability: cooldown steps its cast runs (rule, step, seconds after the cast)
    cast_sets: Vec<Vec<(usize, usize, f64)>>,
    /// The real state, kept while a play runs on the model's own fields
    last_cast: Vec<Option<f64>>,
    ready_at: Vec<Option<f64>>,
    group_free: Vec<f64>,
    active: Vec<Option<f64>>,
    levels: Vec<u8>,
}

impl Forward {
    pub(super) fn new(model: &NpcModel) -> Self {
        let n = model.abilities.len();
        // a health test only HP falling past can pass stays passed: `ready` holds it until then
        let takes_turns = |i: &usize| {
            model
                .src(*i)
                .hp
                .as_ref()
                .is_none_or(|t| matches!(t.op, HpOp::Lt | HpOp::Lte))
        };
        let paced = (0..n).filter(|&i| {
            let a = model.src(i);
            a.prio.is_some()
                && a.cd == 0.0
                && !a.passive
                && a.gate.is_none()
                && !a.hidden
                && a.hp.is_none()
                && !model.abilities[i].need.is_empty()
        });
        let mut actors: Vec<usize> = model.pushers.iter().copied().filter(takes_turns).chain(paced).collect();
        actors.sort_by_key(|&i| std::cmp::Reverse(model.src(i).prio));

        let mut moves_stage = vec![false; n];
        let mut cast_sets = vec![Vec::new(); n];
        for (r, rule) in model.data.rules.iter().enumerate() {
            if rule.on.kind != super::RuleKind::Cast {
                continue;
            }
            let Some(&i) = rule.on.ability.and_then(|id| model.by_id.get(&id)) else {
                continue;
            };
            if rule.steps.iter().any(|s| matches!(s, Step::Stage { .. })) {
                moves_stage[i] = true;
                continue;
            }
            let mut after = rule.on.delay;
            for (k, step) in rule.steps.iter().enumerate() {
                match step {
                    Step::Wait { wait } => after += wait,
                    _ => cast_sets[i].push((r, k, after)),
                }
            }
        }
        let mut forward = Self {
            ordered: Vec::new(),
            actors,
            moves_stage,
            cast_sets,
            last_cast: Vec::with_capacity(n),
            ready_at: Vec::with_capacity(n),
            group_free: Vec::with_capacity(n),
            active: Vec::with_capacity(model.active.len()),
            levels: Vec::with_capacity(model.levels.len()),
        };
        forward.ordered = (0..n).map(|i| forward.is_ordered(model, i)).collect();
        forward
    }

    /// It takes turns itself, nothing at or above its priority is a coin flip or has a same-priority
    /// twin, and twins below it keep the NPC busy equally long. A conditional rival (`requires`) is
    /// played through `ready`; equal priorities in different logged modes are never twins
    fn is_ordered(&self, model: &NpcModel, index: usize) -> bool {
        let a = model.src(index);
        // with `hp_forward`, a below-X% health test is played once it passes (falling HP keeps it passed)
        let hp_held =
            a.hp.as_ref()
                .is_some_and(|t| !model.data.hp_forward || !matches!(t.op, HpOp::Lt | HpOp::Lte));
        if !model.pushers.contains(&index) || hp_held || a.chance < 100 || a.requires.is_some() {
            return false;
        }
        if self.moves_stage[index] {
            return false;
        }
        if model.data.ties {
            return true;
        }
        self.actors.iter().all(|&b| {
            let rival = model.src(b);
            let mut twins = self.actors.iter().filter(|&&c| {
                let other = model.src(c);
                c != b
                    && other.prio == rival.prio
                    && (rival.stages.is_empty()
                        || other.stages.is_empty()
                        || other.stages.iter().any(|s| rival.stages.contains(s)))
                    && !apart(model, b, c)
            });
            if rival.prio >= a.prio {
                twins.next().is_none() && rival.chance == 100
            } else {
                twins.all(|&c| hold(model.src(c)) == hold(rival))
            }
        })
    }
}

/// Never usable together: each needs a logged mode the other does not (Melee / Ranged Mode)
fn apart(model: &NpcModel, a: usize, b: usize) -> bool {
    let (na, nb) = (&model.abilities[a].need, &model.abilities[b].need);
    !na.is_empty() && !nb.is_empty() && !na.iter().any(|t| nb.contains(t))
}

impl NpcModel {
    /// The forward-played prediction, or None when forward play does not apply to this ability
    pub(super) fn play_forward(
        &mut self,
        index: usize,
        now: f64,
        hp: f64,
        timeline: &[(f64, u8)],
        sets: &[(f64, usize, usize)],
    ) -> Option<Prediction> {
        let mut fwd = self.forward.take()?;
        // a health test not passed yet: the turn waits on HP, not on the order
        if !fwd.ordered[index] || self.src(index).hp.is_some_and(|t| !t.passes(hp)) {
            self.forward = Some(fwd);
            return None;
        }
        fwd.last_cast.clone_from(&self.last_cast);
        fwd.ready_at.clone_from(&self.ready_at);
        fwd.group_free.clone_from(&self.group_free);
        fwd.active.clone_from(&self.active);
        fwd.levels.clone_from(&self.levels);
        let (busy_until, off_gcd_until, cast_by) = (self.busy_until, self.off_gcd_until, self.cast_by);
        let at = self.play(&fwd, index, now, hp, timeline, sets);
        std::mem::swap(&mut self.last_cast, &mut fwd.last_cast);
        std::mem::swap(&mut self.ready_at, &mut fwd.ready_at);
        std::mem::swap(&mut self.group_free, &mut fwd.group_free);
        std::mem::swap(&mut self.active, &mut fwd.active);
        std::mem::swap(&mut self.levels, &mut fwd.levels);
        self.busy_until = busy_until;
        self.off_gcd_until = off_gcd_until;
        self.cast_by = cast_by;
        self.forward = Some(fwd);
        Some(
            at.filter(|(t, _)| t.is_finite())
                .map_or(IMPOSSIBLE, |(t, rivals)| Prediction {
                    time: Some((t * 1000.0).round() / 1000.0),
                    contested: false,
                    tied: false,
                    rivals,
                }),
        )
    }

    /// Runs on the model's own state; the caller restores it. Returns the turn's time and how many
    /// equal-priority rivals are ready at it
    fn play(
        &mut self,
        fwd: &Forward,
        index: usize,
        now: f64,
        hp: f64,
        timeline: &[(f64, u8)],
        sets: &[(f64, usize, usize)],
    ) -> Option<(f64, u8)> {
        let a = self.src(index);
        let ties = self.data.ties;
        let mut sets = sets.to_vec();
        let mut cursor = now.max(self.free_at());
        // the turn's time is exact when it starts on the end of a cast's hold; after an idle gap or a
        // lock it is only known to within the filler swing in progress
        let mut exact = self.free_at() >= now;
        // the end of a cast that finishes as its GCD does: an off-GCD instant taking the first of the two
        // picks there takes no turn (rule 4.1; Grob'thok's Reinforcements beside Roar after Overhead Smash)
        let mut double = self.double_at;
        // an off-GCD ability waits out a hold only up to the default GCD (rule 4.1): from here it can go
        // inside the hold before the next pick (Kell Dragon's charge clone 1.5s into Vomit Pool's 3s)
        let mut off_from = now.max(self.off_gcd_until);
        // never usable from here: not allowed now and no coming stage allows it
        if !allowed(a, self.stage_at(timeline, cursor)) && !timeline.iter().any(|&(w, s)| w > cursor && allowed(a, s)) {
            return None;
        }
        if self.ready(index, cursor, hp).is_infinite() && !self.resettable[index] {
            return None;
        }
        for _ in 0..MAX_TURNS {
            if cursor > now + MAX_AHEAD {
                return None;
            }
            while off_from < cursor - READY_EPS {
                self.off_gcd_until = off_from;
                let stage = self.stage_at(timeline, off_from);
                // soonest first; actors are by priority, so a tie keeps the higher one
                let soonest = fwd
                    .actors
                    .iter()
                    .filter(|&&b| is_off_gcd(self.src(b)) && allowed(self.src(b), stage))
                    .map(|&b| (self.ready(b, off_from, hp), b))
                    .min_by(|x, y| x.0.total_cmp(&y.0));
                let Some((at, b)) = soonest.filter(|&(at, _)| at < cursor - READY_EPS) else {
                    break;
                };
                if b == index {
                    return Some((at, 0));
                }
                if fwd.moves_stage[b] {
                    return None;
                }
                self.play_cast(fwd, b, at, &mut sets);
                off_from = at + DEFAULT_LOCKOUT;
            }
            while let Some(&(when, rule, step)) = sets.first()
                && when <= cursor + READY_EPS
            {
                sets.remove(0);
                self.apply_set(when, rule, step);
            }
            self.busy_until = cursor;
            self.off_gcd_until = cursor;
            let stage = self.stage_at(timeline, cursor);
            let mut next = f64::INFINITY;
            let mut due = None;
            for &b in &fwd.actors {
                if !allowed(self.src(b), stage) {
                    continue;
                }
                // under an open `one_of` either member may be the locked one: neither takes a turn ahead
                // of a lower-priority ability (its bar takes the earlier moment and moves later if the
                // member goes). Higher ones keep the member's hold: skipping it there doubled Primal
                // Fear's false bars
                if self.src(index).prio < self.src(b).prio
                    && !self.one_of.iter().any(|&(m, _)| m == index)
                    && self.one_of.iter().any(|&(m, lock)| m == b && cursor < lock)
                {
                    continue;
                }
                let ready = self.ready(b, cursor, hp);
                if ready <= cursor + READY_EPS {
                    due = Some(b);
                    break;
                }
                next = next.min(ready);
            }
            let Some(mut b) = due else {
                let stage_change = timeline.iter().map(|w| w.0).find(|&w| w > cursor);
                let step = sets.first().map(|s| s.0);
                let wake = stage_change.unwrap_or(f64::INFINITY).min(step.unwrap_or(f64::INFINITY));
                // an idle NPC is mid filler swing when the ability comes ready: the turn starts late
                cursor = if next <= wake {
                    next + self.data.idle_delay
                } else {
                    wake
                };
                exact = false;
                off_from = cursor;
                if cursor.is_infinite() {
                    return None;
                }
                continue;
            };
            // a random pick among equal priorities: play it as won by the predicted ability. When the
            // turn's time is not exact, one ready within the tie window after it is in the pick
            let pick_eps = if exact {
                READY_EPS
            } else {
                READY_EPS.max(self.data.tie_window)
            };
            if ties
                && self.src(b).prio == self.src(index).prio
                && allowed(self.src(index), stage)
                && self.ready(index, cursor, hp) <= cursor + pick_eps
            {
                b = index;
            }
            if b == index {
                let cursor = cursor.max(self.ready(index, cursor, hp).min(cursor + pick_eps));
                let prio = self.src(index).prio;
                let rivals = fwd
                    .actors
                    .iter()
                    .filter(|&&c| {
                        ties && c != index
                            && self.src(c).prio == prio
                            && allowed(self.src(c), stage)
                            && self.ready(c, cursor, hp) <= cursor + pick_eps
                    })
                    .count();
                return Some((cursor, rivals.min(255) as u8));
            }
            // a lower turn in its cooldown group locks it out: no tie, play on (Corruptor Zero's Mine
            // before the Field)
            let locks = self.src(b).group_cd > 0.0 && self.src(b).group == self.src(index).group;
            if self.src(b).prio < self.src(index).prio && !locks {
                let mine = self.ready(index, cursor, hp);
                let stage = self.stage_at(timeline, mine);
                // only a tie with the lower turn: nothing above it is ready by then
                let clear = fwd
                    .actors
                    .iter()
                    .take_while(|&&c| self.src(c).prio > self.src(index).prio)
                    .all(|&c| !allowed(self.src(c), stage) || self.ready(c, cursor, hp) > mine + READY_EPS);
                if mine <= cursor + NEAR_TIE && allowed(self.src(index), stage) && clear {
                    return Some((mine, 0));
                }
            }
            if fwd.moves_stage[b] {
                return None;
            }
            let rival = self.src(b);
            let free_pick = rival.off_gcd
                && rival.cast == 0.0
                && rival.channel == 0.0
                && rival.gate.is_none()
                && double.is_some_and(|d| (cursor - d).abs() <= super::JITTER);
            self.play_cast(fwd, b, cursor, &mut sets);
            if free_pick {
                double = None;
                off_from = cursor;
                continue;
            }
            double = self.double(b, cursor);
            let played = self.src(b);
            off_from = cursor + (played.cast + played.channel).max(hold(played).min(DEFAULT_LOCKOUT));
            cursor += hold(played);
            exact = true;
        }
        None
    }

    /// The priority board: per ability that takes turns, (id, priority, when its cooldown and modes allow
    /// it, ignoring the boss's current cast; infinite = not usable in this stage, its last cast), and the
    /// boss's current turn (id, start, end of its hold). Filler is left out: it never takes a turn
    fn shown_as(&self, id: i64) -> i64 {
        use crate::game_data::model_ability_name as named;
        if named(id).is_some() {
            return id;
        }
        self.data
            .rules
            .iter()
            .filter(|r| r.on.kind == super::RuleKind::Cast && r.on.ability == Some(id))
            .flat_map(|r| &r.steps)
            .find_map(|step| match step {
                Step::Reset { reset } => reset.iter().copied().find(|&r| named(r).is_some()),
                _ => None,
            })
            .unwrap_or(id)
    }

    pub(crate) fn board(&mut self, now: f64, hp: f64) -> Board {
        let Some(mut fwd) = self.forward.take() else {
            return Board::default();
        };
        let actors = fwd.actors.clone();
        // the ability cast, not another member of its shared cooldown stamped at the same time
        let cast_by = self.cast_by;
        let mut turn = actors
            .iter()
            .filter_map(|&i| self.last_cast[i].map(|t| (i, t)))
            .max_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then((Some(a.0) == cast_by).cmp(&(Some(b.0) == cast_by)))
            })
            .map(|(i, t)| (self.src(i).id, t, t + hold(self.src(i))));
        // played on the model's own state, restored below
        fwd.last_cast.clone_from(&self.last_cast);
        fwd.ready_at.clone_from(&self.ready_at);
        fwd.group_free.clone_from(&self.group_free);
        fwd.active.clone_from(&self.active);
        fwd.levels.clone_from(&self.levels);
        // a scripted cast the current one enables (Hungering Bite's bite after the immobilize) is part of
        // the same turn: play it, lockout tags and all, so the board reads as after it
        if let Some((_, start, end)) = turn.as_mut() {
            let (busy, off) = (self.busy_until, self.off_gcd_until);
            self.busy_until = f64::NEG_INFINITY;
            self.off_gcd_until = f64::NEG_INFINITY;
            let follow = actors
                .iter()
                .copied()
                .filter(|&i| self.src(i).cd >= super::SCRIPTED_CD && self.last_cast[i].is_none_or(|t| t < *start))
                .map(|i| (i, self.ready(i, *start, hp)))
                .filter(|&(_, at)| at <= *end + READY_EPS)
                .max_by_key(|&(i, _)| self.src(i).prio);
            if let Some((i, at)) = follow {
                let at = at.max(*end);
                self.play_cast(&fwd, i, at, &mut Vec::new());
                *end = at + hold(self.src(i));
            }
            self.cast_by = cast_by;
            self.busy_until = busy;
            self.off_gcd_until = off;
        }
        // the boss's own cast is the top bar: each row shows only what its cooldown and modes allow.
        // Times are measured from its last cast (or `now` before its first), so they change only on casts
        let anchor = turn.map_or(now, |t| t.1);
        // a phase change already scheduled (XR-53's 2:00 transition) takes abilities away before they are free
        let (timeline, _) = self.schedule(hp);
        let (busy, off) = (self.busy_until, self.off_gcd_until);
        self.busy_until = f64::NEG_INFINITY;
        self.off_gcd_until = f64::NEG_INFINITY;
        // scripted abilities (fired by the fight's script, not a cooldown) and filler never sit on the board
        let rows = actors
            .iter()
            .filter(|&&i| ROW_CD.contains(&self.src(i).cd))
            .map(|&i| {
                let a = self.src(i);
                let usable = allowed(a, self.stage);
                // measured from the last cast, not the clock: a free ability keeps its time. A lockout tag
                // the current cast puts on later (XR-53's no-casts after Lethal Strike) counts at the pick
                let mut ready = if usable {
                    self.ready(i, anchor, hp)
                } else {
                    f64::INFINITY
                };
                if let Some((_, _, end)) = turn
                    && ready < end
                {
                    let at_pick = self.ready(i, end, hp);
                    if at_pick > end + READY_EPS {
                        ready = at_pick;
                    }
                }
                if ready.is_finite() && !allowed(a, self.stage_at(&timeline, ready)) {
                    ready = f64::INFINITY;
                }
                let off_cooldown = if !usable || ready.is_infinite() {
                    f64::INFINITY
                } else if a.requires.is_some() {
                    ready
                } else {
                    match (self.ready_at[i], self.last_cast[i]) {
                        (Some(at), _) => at,
                        (None, Some(t)) => t + a.cast + a.cd,
                        (None, None) if a.cd >= super::SCRIPTED_CD && !self.abilities[i].opener => f64::INFINITY,
                        // never cast: its opening cooldown is a rule's `ready_at`, else ready from the start
                        (None, None) => ready,
                    }
                    .max(self.group_free[i])
                };
                BoardRow {
                    id: a.id,
                    shown: self.shown_as(a.id),
                    prio: a.prio.unwrap_or(0),
                    off_cooldown,
                    free: ready,
                    hold: hold(a),
                    last: self.last_cast[i],
                    usable,
                }
            })
            .collect();
        self.busy_until = busy;
        self.off_gcd_until = off;
        std::mem::swap(&mut self.last_cast, &mut fwd.last_cast);
        std::mem::swap(&mut self.ready_at, &mut fwd.ready_at);
        std::mem::swap(&mut self.group_free, &mut fwd.group_free);
        std::mem::swap(&mut self.active, &mut fwd.active);
        std::mem::swap(&mut self.levels, &mut fwd.levels);
        self.cast_by = cast_by;
        self.forward = Some(fwd);
        let failed = self.failed.is_some_and(|(j, _)| {
            turn.is_some_and(|(id, start, _)| self.src(j).id == id && self.last_cast[j] == Some(start))
        });
        Board { turn, rows, failed }
    }

    /// A played turn's cast: cooldowns, tag effects it starts, cooldown steps its cast rules run
    fn play_cast(&mut self, fwd: &Forward, b: usize, at: f64, sets: &mut Vec<(f64, usize, usize)>) {
        self.mark_cast(b, at);
        self.start_cast_effects(self.src(b).id, at);
        for &(rule, step, after) in &fwd.cast_sets[b] {
            if after <= READY_EPS {
                self.apply_set(at + after, rule, step);
            } else {
                let i = sets.partition_point(|s| s.0 <= at + after);
                sets.insert(i, (at + after, rule, step));
            }
        }
    }
}
