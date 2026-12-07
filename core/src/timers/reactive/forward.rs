//! Forward play: from the next free moment, the highest-priority ready ability takes the turn, turn
//! after turn, until the predicted one does. Used only where that order is certain (`ordered`) and
//! only for NPCs whose model turns it on. Bounded in turns and seconds ahead.

use super::{IMPOSSIBLE, NpcModel, Prediction, Step, allowed, hold};

/// An ability this close to ready at a free moment goes (0 and 0.25 score worse in the sim)
const READY_EPS: f64 = 0.1;
const MAX_TURNS: usize = 96;
/// A lower-priority turn this close before the predicted ability is ready is a near tie: the NPC's
/// turns drift late, so the predicted one may win the slot. Its bar takes that earlier moment (a later
/// cast holds it at zero as "~0"; a bar never jumps down). One boss GCD
const NEAR_TIE: f64 = 1.5;
const MAX_AHEAD: f64 = 180.0;

pub(super) struct Forward {
    /// Abilities that take turns, highest priority first: pushers without a health test, and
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
}

impl Forward {
    pub(super) fn new(model: &NpcModel) -> Self {
        let n = model.abilities.len();
        let takes_turns = |i: &usize| model.src(*i).hp.is_none();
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
        };
        forward.ordered = (0..n).map(|i| forward.is_ordered(model, i)).collect();
        forward
    }

    /// It takes turns itself, nothing at or above its priority is a coin flip or has a same-priority
    /// twin, and twins below it keep the NPC busy equally long. A conditional rival (`requires`) is
    /// played through `ready`; equal priorities in different logged modes are never twins
    fn is_ordered(&self, model: &NpcModel, index: usize) -> bool {
        let a = model.src(index);
        if !model.pushers.contains(&index) || a.hp.is_some() || a.chance < 100 || a.requires.is_some() {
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
        if !fwd.ordered[index] {
            self.forward = Some(fwd);
            return None;
        }
        fwd.last_cast.clone_from(&self.last_cast);
        fwd.ready_at.clone_from(&self.ready_at);
        fwd.group_free.clone_from(&self.group_free);
        fwd.active.clone_from(&self.active);
        let busy_until = self.busy_until;
        let at = self.play(&fwd, index, now, hp, timeline, sets);
        std::mem::swap(&mut self.last_cast, &mut fwd.last_cast);
        std::mem::swap(&mut self.ready_at, &mut fwd.ready_at);
        std::mem::swap(&mut self.group_free, &mut fwd.group_free);
        std::mem::swap(&mut self.active, &mut fwd.active);
        self.busy_until = busy_until;
        self.forward = Some(fwd);
        Some(at.map_or(IMPOSSIBLE, |(t, rivals)| Prediction {
            time: Some((t * 1000.0).round() / 1000.0),
            contested: false,
            tied: false,
            rivals,
        }))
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
            while let Some(&(when, rule, step)) = sets.first()
                && when <= cursor + READY_EPS
            {
                sets.remove(0);
                self.apply_set(when, rule, step);
            }
            self.busy_until = cursor;
            let stage = self.stage_at(timeline, cursor);
            let mut next = f64::INFINITY;
            let mut due = None;
            for &b in &fwd.actors {
                if !allowed(self.src(b), stage) {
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
            if self.src(b).prio < self.src(index).prio {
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
            self.mark_cast(b, cursor);
            self.start_cast_effects(self.src(b).id, cursor);
            for &(rule, step, after) in &fwd.cast_sets[b] {
                if after <= READY_EPS {
                    self.apply_set(cursor + after, rule, step);
                } else {
                    let at = sets.partition_point(|s| s.0 <= cursor + after);
                    sets.insert(at, (cursor + after, rule, step));
                }
            }
            cursor += hold(self.src(b));
            exact = true;
        }
        None
    }
}
