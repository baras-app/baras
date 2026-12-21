//! The model of one live NPC: what it has cast, how long it is busy, which stage it is in, and from
//! that, when each of its abilities comes next.
//!
//! Cooldowns start at cast end. Only strictly higher priorities push a prediction; equal-priority
//! rivals and a chance under 100% only mark it contested. Every logged cast still sets busy-until
//! and cooldowns, so later predictions start from what really happened.

use std::sync::Arc;

use hashbrown::HashMap;

use super::data::{AbilityData, NpcData, RuleKind, Step};

#[path = "forward.rs"]
mod forward;

pub(crate) use forward::{Board, BoardRow};
#[path = "modes.rs"]
mod modes;

const DEFAULT_LOCKOUT: f64 = 1.5;
/// Log timestamps against the boss's turn: closer than this to a lockout end counts as free
const JITTER: f64 = 0.25;
/// How late past its retry time a failed channel's recast still counts as the same turn
const RETRY_SLACK: f64 = 3.0;
/// The death of a channel's target counts this long after the channel: the hit that kills is logged late
const TARGET_DEATH_SLACK: f64 = 0.5;
/// Data cooldown meaning "never by itself": enabled only by another ability
const SCRIPTED_CD: f64 = 1000.0;
/// A timed stage step can run this far behind the logged pull start
const LATE_STAGE: f64 = 3.0;
/// A ready time this close past busy-until is on time: the NPC was not idle
const TIE_EPS: f64 = 0.01;
/// A hold this short (Revan's pool spawner, 0.1s) does not take the NPC's turn
const INSTANT_HOLD: f64 = 0.5;
const HORIZON: f64 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Prediction {
    /// None = not possible now (stage, or a pending step overrides it first)
    pub time: Option<f64>,
    pub contested: bool,
    /// A higher-priority rival may go first (a near tie in an idle gap): a timer that opts in
    /// (`hold_on_near_tie`) never moves earlier on it
    pub tied: bool,
    /// Equal-priority abilities ready at the same slot: the time holds only if it wins the pick
    pub rivals: u8,
}

const IMPOSSIBLE: Prediction = Prediction {
    time: None,
    contested: false,
    tied: false,
    rivals: 0,
};

#[derive(Clone, Copy)]
enum Pending {
    Stage(u8),
    Fire(usize),
    /// A cooldown step: (rule, step)
    Set(usize, usize),
}

struct Ability {
    /// Index into `NpcData::abilities`
    src: usize,
    shared: Option<u16>,
    /// Caster tags it needs / is blocked by, among those the model can follow
    need: Vec<u16>,
    block: Vec<u16>,
    /// Predicted: a pusher, or bound to a mode the model cannot follow
    candidate: bool,
    /// The AI's once-a-stage opener (Revan's Shatter): cd >= 1000 with a stage list and no
    /// equal-priority twin in those stages (Soa's Final Hurl Target variants are a choice of one)
    opener: bool,
}

struct TagFx {
    /// Its tags; a stacking effect lists them once per charge level, lowest first
    tags: Vec<u16>,
    stacks: u8,
    duration: f64,
    /// Index of the effect its expiry calls
    then: Option<usize>,
    /// Busy this long from the moment a clock's expiry starts this effect (the mode switch)
    switch_gcd: f64,
}

impl TagFx {
    /// The tags it carries at this many charges
    fn tags_at(&self, level: u8) -> &[u16] {
        match self.stacks {
            0 => &self.tags,
            n => &self.tags[..self.tags.len() / n as usize * level.min(n) as usize],
        }
    }
}

pub(crate) struct NpcModel {
    data: Arc<NpcData>,
    abilities: Vec<Ability>,
    by_id: HashMap<i64, usize>,
    /// Ability indices that take turns, highest priority first
    pushers: Vec<usize>,
    /// Stages an exported rule sets; any other stage is followed from casts
    rule_stages: Vec<u8>,
    tag_fx: Vec<TagFx>,
    /// Per tagged effect: when it was applied
    active: Vec<Option<f64>>,
    /// Per tagged effect: charges while up (1 unless it stacks)
    levels: Vec<u8>,
    last_cast: Vec<Option<f64>>,
    /// The ability last cast: a shared cooldown stamps its whole group in `last_cast`
    cast_by: Option<usize>,
    /// Per ability: a cooldown step set it ready at this time (infinite = locked); cleared by its cast
    ready_at: Vec<Option<f64>>,
    /// Per ability: some cooldown step names it
    resettable: Vec<bool>,
    /// Per ability: when its cooldown group is free again
    group_free: Vec<f64>,
    busy_until: f64,
    /// When an off-GCD ability is free: casts and channels, and no GCD past the default
    off_gcd_until: f64,
    /// The end of a cast that ends as its GCD does: the NPC picks twice there, and an off-GCD
    /// ability taking the first pick takes no turn (Bulo: Pirates and Barrel Throw at one moment)
    double_at: Option<f64>,
    /// The last logged channel of an ability with `retry`, and its start
    channeling: Option<(usize, f64)>,
    /// A failed channel and when it is ready again: its recast repeats the turn, its cast rules
    /// already fired (Huntmaster's Volley after a Shot Roll)
    failed: Option<(usize, f64)>,
    /// An open `one_of` step: its members and when the locked one is ready
    one_of: Vec<(usize, f64)>,
    /// `start_after` NPCs not dead yet; the last death restarts the opening delays
    start_after: Vec<i64>,
    /// Abilities with no cooldown or condition (a saber swing), highest priority first: what the NPC
    /// swings in an idle gap
    fillers: Vec<usize>,
    stage: u8,
    pending: Vec<(f64, u64, Pending)>,
    seq: u64,
    /// (when, stage before) of the last timed stage step
    entered: Option<(f64, u8)>,
    /// Set when the model plays the turns forward
    forward: Option<forward::Forward>,
    /// (gate, barrage): a hidden, cooldown-free ability that outranks every turn in its stages while
    /// the gate's effect is up (XRR-3's missile barrage): the gate holds the NPC for the whole window
    barrages: Vec<(usize, usize)>,
    /// The open window: (when it closes, barrage index)
    barrage: Option<(f64, usize)>,
}

/// How long a cast keeps the caster from picking its next ability
fn hold(a: &AbilityData) -> f64 {
    if a.gcd_missing && a.cast > 0.0 && a.channel == 0.0 {
        return a.cast.max(a.gcd_set); // no GCD of its own: free at cast end
    }
    a.lockout.max(a.cast + a.channel).max(a.gcd_set)
}

/// An instant with no GCD field: it uses a pick but starts no GCD
fn is_off_gcd(a: &AbilityData) -> bool {
    a.off_gcd && a.cast == 0.0 && a.channel == 0.0 && a.gate.is_none() && a.hp.is_none()
}

fn allowed(a: &AbilityData, stage: u8) -> bool {
    a.stages.is_empty() || a.stages.contains(&stage)
}

fn insert_sorted(queue: &mut Vec<(f64, u64, Pending)>, item: (f64, u64, Pending)) {
    let at = queue.partition_point(|p| p.0.total_cmp(&item.0).then(p.1.cmp(&item.1)).is_le());
    queue.insert(at, item);
}

impl NpcModel {
    /// Shown on the boss priority board
    pub(crate) fn on_board(&self) -> bool {
        self.data.board
    }

    pub fn new(data: Arc<NpcData>, master: bool) -> Self {
        // rules for the other mode are dropped once here, so every rule index below is this mode's
        let data = if data.rules.iter().any(|r| r.on.master.is_some_and(|m| m != master)) {
            let rules = data
                .rules
                .iter()
                .filter(|r| r.on.master.is_none_or(|m| m == master))
                .cloned()
                .collect();
            Arc::new(NpcData {
                rules,
                ..(*data).clone()
            })
        } else {
            data
        };
        let source = Arc::clone(&data);
        // (tag, charges): level 1 for every tag, higher levels only from a stacking effect
        let mut tag_ids: HashMap<(&str, u8), u16> = HashMap::new();
        for e in &source.tag_effects {
            for level in 1..=e.stacks.max(1) {
                for tag in &e.tags {
                    let next = tag_ids.len() as u16;
                    tag_ids.entry((tag.as_str(), level)).or_insert(next);
                }
            }
        }
        let first_with_effect = |effect: i64| source.tag_effects.iter().position(|e| e.effect == effect);
        let mut tag_fx = data
            .tag_effects
            .iter()
            .map(|e| TagFx {
                tags: (1..=e.stacks.max(1))
                    .flat_map(|level| e.tags.iter().map(move |t| (t.as_str(), level)))
                    .map(|key| tag_ids[&key])
                    .collect(),
                stacks: e.stacks,
                duration: e.duration,
                then: e.then.and_then(first_with_effect),
                switch_gcd: 0.0,
            })
            .collect::<Vec<_>>();
        for (i, e) in data.tag_effects.iter().enumerate() {
            if let Some(next) = tag_fx[i].then {
                tag_fx[next].switch_gcd = tag_fx[next].switch_gcd.max(e.expire_gcd);
            }
        }

        let mut groups: HashMap<&str, u16> = HashMap::new();
        let mut abilities: Vec<Ability> = Vec::new();
        let mut by_id: HashMap<i64, usize> = HashMap::new();
        let mut pushers = Vec::new();
        for (src, a) in source.abilities.iter().enumerate() {
            if (a.master_only && !master) || (a.not_master && master) {
                continue;
            }
            let tracked = |gates: &[super::data::TagGate]| {
                gates
                    .iter()
                    .filter(|g| g.on == "caster")
                    .filter_map(|g| {
                        tag_ids
                            .get(&(g.tag.as_str(), g.count.clamp(1, u8::MAX as u32) as u8))
                            .copied()
                    })
                    .collect::<Vec<u16>>()
            };
            let (need, block, needs_any) = match &a.tags {
                Some(t) => (tracked(&t.requires), tracked(&t.blocked), !t.requires.is_empty()),
                None => (Vec::new(), Vec::new(), false),
            };
            // hidden = never logged: its turns cannot be followed
            let candidate = a.prio.is_some() && a.cd > 0.0 && !a.passive && a.gate.is_none() && !a.hidden;
            // needs a mode the log does not show, a distant target or one the script provides:
            // predicted, but never pushes
            let mode_bound = (needs_any && need.is_empty()) || a.min_range > 0.0 || a.needs_target;
            let next_group = groups.len() as u16;
            let ability = Ability {
                src,
                shared: a.shared.as_deref().map(|g| *groups.entry(g).or_insert(next_group)),
                need,
                block,
                candidate,
                opener: false,
            };
            let index = match by_id.get(&a.id) {
                Some(&i) => {
                    abilities[i] = ability;
                    pushers.retain(|&p| p != i);
                    i
                }
                None => {
                    abilities.push(ability);
                    by_id.insert(a.id, abilities.len() - 1);
                    abilities.len() - 1
                }
            };
            if candidate && !mode_bound {
                pushers.push(index);
            }
        }
        pushers.sort_by_key(|&i| std::cmp::Reverse(source.abilities[abilities[i].src].prio));
        let mut fillers: Vec<usize> = (0..abilities.len())
            .filter(|&i| {
                let a = &source.abilities[abilities[i].src];
                a.prio.is_some()
                    && a.cd == 0.0
                    && !a.passive
                    && !a.hidden
                    && a.gate.is_none()
                    && a.hp.is_none()
                    && a.requires.is_none()
                    && a.tags
                        .as_ref()
                        .is_none_or(|t| t.requires.is_empty() && t.blocked.is_empty())
            })
            .collect();
        fillers.sort_by_key(|&i| std::cmp::Reverse(source.abilities[abilities[i].src].prio));
        let once = |a: &AbilityData| a.prio.is_some() && a.cd >= SCRIPTED_CD && !a.stages.is_empty();
        for i in 0..abilities.len() {
            let a = &source.abilities[abilities[i].src];
            abilities[i].opener = once(a)
                && !abilities.iter().enumerate().any(|(j, b)| {
                    let b = &source.abilities[b.src];
                    j != i && once(b) && b.prio == a.prio && b.stages.iter().any(|s| a.stages.contains(s))
                });
        }

        let barrages = (0..abilities.len())
            .filter_map(|i| {
                let a = &source.abilities[abilities[i].src];
                let req = a.requires.as_ref().filter(|r| r.window > 0.0)?;
                let outranks = !pushers.iter().any(|&p| {
                    let rival = &source.abilities[abilities[p].src];
                    rival.prio >= a.prio && (a.stages.is_empty() || rival.stages.iter().any(|s| a.stages.contains(s)))
                });
                (a.hidden && a.prio.is_some() && a.cd == 0.0 && outranks)
                    .then(|| by_id.get(&req.ability).map(|&gate| (gate, i)))
                    .flatten()
            })
            .collect();

        let mut resettable = vec![false; abilities.len()];
        for step in source.rules.iter().flat_map(|r| &r.steps) {
            let ids: Vec<i64> = match step {
                Step::Cooldowns { cooldowns } => cooldowns.keys().filter_map(|id| id.parse().ok()).collect(),
                Step::AtLeast { at_least: ids } | Step::OneOf { one_of: ids } => {
                    ids.keys().filter_map(|id| id.parse().ok()).collect()
                }
                Step::Reset { reset } => reset.clone(),
                _ => continue,
            };
            for i in ids.iter().filter_map(|id| by_id.get(id)) {
                resettable[*i] = true;
            }
        }
        let mut rule_stages = Vec::new();
        for rule in source.rules.iter().filter(|r| r.on.kind != RuleKind::Spawn) {
            for step in &rule.steps {
                if let Step::Stage { stage } = step
                    && !rule_stages.contains(stage)
                {
                    rule_stages.push(*stage);
                }
            }
        }
        let start_after = data.start_after.clone();
        let mut model = Self {
            active: vec![None; tag_fx.len()],
            levels: vec![1; tag_fx.len()],
            last_cast: vec![None; abilities.len()],
            cast_by: None,
            ready_at: vec![None; abilities.len()],
            resettable,
            group_free: vec![f64::NEG_INFINITY; abilities.len()],
            data,
            abilities,
            by_id,
            pushers,
            rule_stages,
            tag_fx,
            busy_until: f64::NEG_INFINITY,
            off_gcd_until: f64::NEG_INFINITY,
            double_at: None,
            channeling: None,
            failed: None,
            one_of: Vec::new(),
            start_after,
            fillers,
            stage: 1,
            pending: Vec::new(),
            entered: None,
            seq: 0,
            forward: None,
            barrages,
            barrage: None,
        };
        if model.data.forward.applies(master) {
            model.forward = Some(forward::Forward::new(&model));
        }
        model
    }

    #[cfg(test)]
    pub(crate) fn stage(&self) -> u8 {
        self.stage
    }

    fn src(&self, index: usize) -> &AbilityData {
        &self.data.abilities[self.abilities[index].src]
    }

    // ─── Events ──────────────────────────────────────────────────────────────

    fn push(&mut self, t: f64, item: Pending) {
        self.seq += 1;
        insert_sorted(&mut self.pending, (t, self.seq, item));
    }

    fn expand(&mut self, mut t: f64, rule: usize) {
        let data = Arc::clone(&self.data);
        for (k, step) in data.rules[rule].steps.iter().enumerate() {
            match step {
                Step::Wait { wait } => t += wait,
                Step::Stage { stage } => self.push(t, Pending::Stage(*stage)),
                Step::Cooldowns { .. } | Step::AtLeast { .. } | Step::OneOf { .. } | Step::Reset { .. } => {
                    self.push(t, Pending::Set(rule, k))
                }
            }
        }
    }

    /// A cooldown step taking effect at `t`
    fn apply_set(&mut self, t: f64, rule: usize, step: usize) {
        let data = Arc::clone(&self.data);
        match &data.rules[rule].steps[step] {
            Step::Cooldowns { cooldowns } => {
                for (id, secs) in cooldowns {
                    if let Some(&i) = id.parse().ok().and_then(|id: i64| self.by_id.get(&id)) {
                        self.ready_at[i] = Some(secs.map_or(f64::INFINITY, |s| t + s));
                    }
                }
            }
            Step::AtLeast { at_least } => {
                for (id, secs) in at_least {
                    if let Some(&i) = id.parse().ok().and_then(|id: i64| self.by_id.get(&id)) {
                        self.lengthen(i, t + secs);
                    }
                }
            }
            Step::Reset { reset } => {
                for &i in reset.iter().filter_map(|id| self.by_id.get(id)) {
                    self.ready_at[i] = Some(t);
                }
            }
            Step::Wait { .. } | Step::Stage { .. } | Step::OneOf { .. } => {}
        }
    }

    /// Ready no sooner than `until`; a running cooldown that ends later is kept
    fn lengthen(&mut self, i: usize, until: f64) {
        let a = self.src(i);
        let own = self.ready_at[i].or_else(|| self.last_cast[i].map(|c| c + a.cast + a.cd));
        self.ready_at[i] = Some(own.map_or(until, |o| o.max(until)));
    }

    /// A `one_of` step taking effect at `t` (live only)
    fn open_one_of(&mut self, t: f64, rule: usize, step: usize) {
        let data = Arc::clone(&self.data);
        if let Step::OneOf { one_of } = &data.rules[rule].steps[step] {
            self.one_of = one_of
                .iter()
                .filter_map(|(id, secs)| {
                    id.parse()
                        .ok()
                        .and_then(|id: i64| self.by_id.get(&id))
                        .map(|&i| (i, t + secs))
                })
                .collect();
        }
    }

    /// Settle an open `one_of` at a cast at `t`: the cast member was not locked, so the others are; a
    /// ready member passed over by a free NPC for a lower-priority pick is the locked one
    fn settle_one_of(&mut self, t: f64, index: Option<usize>, free: bool) {
        self.one_of.retain(|&(_, lock)| t < lock);
        if self.one_of.is_empty() {
            return;
        }
        if let Some(i) = index
            && self.one_of.iter().any(|&(m, _)| m == i)
        {
            for (m, lock) in std::mem::take(&mut self.one_of) {
                if m != i {
                    self.lengthen(m, lock);
                }
            }
            return;
        }
        let Some(prio) = index.and_then(|i| self.src(i).prio).filter(|_| free) else {
            return;
        };
        let passed = self.one_of.iter().copied().find(|&(m, _)| {
            let a = self.src(m);
            let own = self.ready_at[m].or_else(|| self.last_cast[m].map(|c| c + a.cast + a.cd));
            a.prio.is_some_and(|p| p > prio) && own.is_some_and(|r| r <= t - JITTER) && allowed(a, self.stage)
        });
        if let Some((m, lock)) = passed {
            self.one_of.clear();
            self.lengthen(m, lock);
        }
    }

    fn fire_rules(&mut self, t: f64, kind: RuleKind, ability: Option<i64>) {
        let data = Arc::clone(&self.data);
        for (i, rule) in data.rules.iter().enumerate() {
            if rule.on.kind == kind && (kind != RuleKind::Cast || rule.on.ability == ability) {
                self.push(t + rule.on.delay, Pending::Fire(i));
            }
        }
    }

    /// Combat start at `t`
    pub(crate) fn start(&mut self, t: f64) {
        for i in 0..self.data.rules.len() {
            if self.data.rules[i].on.kind == RuleKind::Spawn {
                self.expand(f64::NEG_INFINITY, i);
            }
        }
        self.advance(f64::NEG_INFINITY, 100.0);
        for (i, e) in self.data.tag_effects.iter().enumerate() {
            self.active[i] = e.at_start.then_some(t + e.offset);
            self.levels[i] = 1;
        }
        self.fire_rules(t, RuleKind::CombatStart, None);
        self.advance(t, 100.0);
    }

    fn advance(&mut self, t: f64, hp: f64) {
        while let Some(&(when, _, item)) = self.pending.first()
            && when <= t
        {
            self.pending.remove(0);
            match item {
                Pending::Stage(stage) => {
                    self.entered = Some((when, self.stage));
                    self.stage = stage;
                }
                Pending::Fire(rule) => {
                    if self.data.rules[rule].on.hp.is_none_or(|test| test.passes(hp)) {
                        self.expand(when, rule);
                    }
                }
                Pending::Set(rule, step) => {
                    self.apply_set(when, rule, step);
                    self.open_one_of(when, rule, step);
                }
            }
        }
    }

    /// A logged cast by this NPC, modelled or not
    pub(crate) fn on_cast(&mut self, t: f64, ability_id: i64, hp: f64) {
        self.advance(t, hp);
        let index = self.by_id.get(&ability_id).copied();
        let mut lockout = DEFAULT_LOCKOUT;
        // inside an open barrage window a cast the AI does not pick by priority is the barrage's own
        // logged turn (XRR-3's Groundfire): it holds the NPC for the barrage's lockout
        let barrage_turn = self.barrage.filter(|&(end, b)| {
            t <= end + JITTER && allowed(self.src(b), self.stage) && index.is_none_or(|i| self.src(i).prio.is_none())
        });
        let mut takes_turn = true;
        // an off-GCD cast takes no turn when the script casts it (no priority: Bulo's Relocate leap)
        // or it is the second pick at a cast end
        let free_pick = index.is_some_and(|i| {
            let a = self.src(i);
            is_off_gcd(a) && (a.prio.is_none() || self.double_at.is_some_and(|d| (t - d).abs() <= JITTER))
        });
        let free = t >= self.busy_until - JITTER;
        if !free_pick {
            self.settle_one_of(t, index, free);
        }
        let repeat = index.is_some_and(|i| self.failed.is_some_and(|(j, ready)| j == i && t <= ready + RETRY_SLACK));
        if repeat {
            self.failed = None;
        }
        // a cast inside a channel that can fail: the channel failed, its cooldown never started
        if !free_pick
            && let Some((j, start)) = self.channeling.take()
            && let Some(retry) = self.src(j).retry
            && t < start + self.src(j).cast + self.src(j).channel - JITTER
        {
            self.ready_at[j] = Some(start + retry);
            self.failed = Some((j, start + retry));
        }
        if let Some(i) = index {
            let a = self.src(i);
            // the cast proves a stage the rules cannot reach
            if !a.stages.is_empty() && !a.stages.contains(&self.stage) {
                let free = a.stages.iter().copied().filter(|s| !self.rule_stages.contains(s));
                let next = free
                    .clone()
                    .filter(|&s| s > self.stage)
                    .min()
                    .or_else(|| free.clone().next());
                if let Some(stage) = next {
                    self.stage = stage;
                }
            }
            self.late_stage(t, i, hp);
            let a = self.src(i);
            lockout = hold(a);
            // health-driven and cast inside a lockout: takes no turn
            takes_turn = !((a.gate.is_some() || a.hp.is_some()) && t < self.busy_until - JITTER);
            // only a channel shows its failure by a cast inside it; a cast's failure needs the logged signal
            let can_fail = a.retry.is_some() && a.channel > 0.0;
            self.mark_cast(i, t);
            if can_fail {
                self.channeling = Some((i, t));
            }
            if let Some(&(_, b)) = self.barrages.iter().find(|&&(gate, _)| gate == i)
                && allowed(self.src(b), self.stage)
                && let Some(req) = &self.src(b).requires
            {
                self.barrage = Some((t + req.window, b));
            }
        }
        if let Some((_, b)) = barrage_turn {
            lockout = hold(self.src(b));
        }
        if free_pick {
            if index.is_some_and(|i| self.src(i).prio.is_some()) {
                self.double_at = None;
            }
        } else {
            if let Some(i) = index {
                let a = self.src(i);
                self.off_gcd_until = self
                    .off_gcd_until
                    .max(t + (a.cast + a.channel).max(lockout.min(DEFAULT_LOCKOUT)));
            }
            if takes_turn {
                self.busy_until = self.busy_until.max(t + lockout);
            }
            self.double_at = index.and_then(|i| self.double(i, t));
        }
        self.start_cast_effects(ability_id, t);
        if !repeat {
            self.fire_rules(t, RuleKind::Cast, Some(ability_id));
        }
        self.advance(t, hp);
    }

    /// The end of a cast that finishes as its GCD does, unless its required mode runs out first (the
    /// last Scatter Blaster of a channel fails): the NPC picks twice there
    fn double(&self, i: usize, t: f64) -> Option<f64> {
        let a = self.src(i);
        let end = t + a.cast;
        (a.cast > 0.0 && a.channel == 0.0 && (a.cast - a.lockout).abs() < 0.05 && self.mode_ready(i, end - 0.01) <= end)
            .then_some(end)
    }

    /// Cooldowns a cast starts: its own, its shared timer's and its cooldown group's
    fn mark_cast(&mut self, i: usize, t: f64) {
        self.cast_by = Some(i);
        let group = self.abilities[i].shared;
        for (j, b) in self.abilities.iter().enumerate() {
            if j == i || (group.is_some() && b.shared == group) {
                self.last_cast[j] = Some(t);
            }
        }
        // its own cooldown runs again; one that only a reset frees is locked until the next reset
        self.ready_at[i] = (self.resettable[i] && self.src(i).cd >= SCRIPTED_CD).then_some(f64::INFINITY);
        let id = self.src(i).id;
        for (k, e) in self.data.tag_effects.iter().enumerate() {
            if let Some(m) = e.cd_mod.as_ref().filter(|m| m.ability == id)
                && let Some(start) = self.active[k]
                && start <= t + JITTER
                && (self.tag_fx[k].duration <= 0.0 || t < start + self.tag_fx[k].duration)
            {
                let a = self.src(i);
                self.ready_at[i] = Some(t + a.cast + a.cd + m.secs);
                self.active[k] = None;
            }
        }
        let free_at = t + self.src(i).cast + self.src(i).group_cd;
        if self.src(i).group_cd > 0.0 {
            for j in 0..self.abilities.len() {
                if self.src(j).group == self.src(i).group {
                    self.group_free[j] = free_at;
                }
            }
        }
    }

    /// Tagged effects the game data starts at this cast
    fn start_cast_effects(&mut self, ability_id: i64, t: f64) {
        for i in 0..self.data.tag_effects.len() {
            let e = &self.data.tag_effects[i];
            if e.cast == Some(ability_id) {
                self.turn_on(i, t + e.offset);
            }
        }
    }

    /// A tagged effect starts at `at`; one already up that stacks gains a charge instead
    fn turn_on(&mut self, i: usize, at: f64) {
        if self.tag_fx[i].stacks > 0 && self.active[i].is_some() {
            self.levels[i] = (self.levels[i] + 1).min(self.tag_fx[i].stacks);
        } else {
            self.active[i] = Some(at);
            self.levels[i] = 1;
        }
    }

    /// The script's clock starts when the boss does, a little after the logged pull start. A cast that
    /// passes over a ready, higher-priority ability the new stage just unlocked proves the stage has not
    /// begun: put it back, and move it and every later timed step to just after this cast.
    fn late_stage(&mut self, t: f64, cast: usize, hp: f64) {
        let a = self.src(cast);
        let Some((when, before)) = self.entered else { return };
        if a.prio.is_none() || a.gate.is_some() || a.hp.is_some() || t - when > LATE_STAGE || !allowed(a, before) {
            return;
        }
        let passed_over = self.pushers.iter().any(|&h| {
            let rival = self.src(h);
            rival.prio > a.prio
                && rival.hp.is_none()
                && self.last_cast[h].is_none()
                && allowed(rival, self.stage)
                && !allowed(rival, before)
                && self.ready(h, t, hp) <= t + JITTER
        });
        if !passed_over {
            return;
        }
        let shift = t + 0.01 - when;
        for step in &mut self.pending {
            if matches!(step.2, Pending::Stage(_)) {
                step.0 += shift;
            }
        }
        self.pending.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        self.push(when + shift, Pending::Stage(self.stage));
        self.stage = before;
        self.entered = None;
    }

    /// Another NPC died: an add's death can fire a rule (Bonethrasher's Gamorrean ends the chase)
    pub(crate) fn on_npc_death(&mut self, t: f64, npc_id: i64, hp: f64) {
        self.advance(t, hp);
        self.on_starter_death(t, npc_id);
        let data = Arc::clone(&self.data);
        for (i, rule) in data.rules.iter().enumerate() {
            if rule.on.kind == RuleKind::NpcDeath && rule.on.npcs.contains(&npc_id) {
                self.push(t + rule.on.delay, Pending::Fire(i));
            }
        }
        self.advance(t, hp);
    }

    /// The death of a `start_after` NPC; the last one starts the opening delays (tag effects on at
    /// combat start) over from `t`. Returns whether it was one of them.
    pub(crate) fn on_starter_death(&mut self, t: f64, npc_id: i64) -> bool {
        let Some(at) = self.start_after.iter().position(|&n| n == npc_id) else {
            return false;
        };
        self.start_after.swap_remove(at);
        if self.start_after.is_empty() {
            for (i, e) in self.data.tag_effects.iter().enumerate() {
                if e.at_start {
                    self.active[i] = Some(t + e.offset);
                    self.levels[i] = 1;
                }
            }
        }
        true
    }

    /// A logged ApplyEffect / RemoveEffect on this NPC. Returns whether the model used it: only the
    /// NPC's own modes and channels count, never what players put on it.
    pub(crate) fn on_effect(&mut self, t: f64, applied: bool, effect_id: i64, hp: f64) -> bool {
        self.advance(t, hp);
        let mut used = false;
        let data = Arc::clone(&self.data);
        for (i, e) in data.tag_effects.iter().enumerate() {
            if e.effect == effect_id {
                if applied {
                    self.turn_on(i, t);
                } else {
                    self.active[i] = None;
                }
                used = true;
                // the clock switched into this mode: the switch keeps him busy
                if applied {
                    self.busy_until = self.busy_until.max(t + self.tag_fx[i].switch_gcd);
                }
            }
        }
        if applied {
            let data = Arc::clone(&self.data);
            for (i, e) in data.tag_effects.iter().enumerate() {
                if e.ended_by == Some(effect_id) {
                    self.active[i] = None;
                    used = true;
                }
                if e.stuns && e.effect == effect_id {
                    self.stun(t, e.duration);
                }
            }
            return used;
        }
        for i in 0..self.data.tag_effects.len() {
            let e = &self.data.tag_effects[i];
            if e.ended_after == Some(effect_id) {
                self.active[i] = None;
                used = true;
            }
        }
        for i in 0..self.data.tag_effects.len() {
            let e = &self.data.tag_effects[i];
            if e.after == Some(effect_id) {
                self.turn_on(i, t + e.offset);
                used = true;
            }
        }
        // the ability's own effect (or its `end_effect`) removed before its channel is over: cut short
        let channel = self
            .by_id
            .get(&effect_id)
            .copied()
            .or_else(|| (0..self.abilities.len()).find(|&i| self.src(i).end_effect.contains(&effect_id)));
        if let Some(i) = channel
            && let Some(cast_at) = self.last_cast[i]
        {
            let a = self.src(i);
            if a.channel > 0.0 && t < cast_at + a.cast + a.channel - JITTER && self.busy_until > t {
                let off_gcd_end = t.max(cast_at + a.lockout.min(DEFAULT_LOCKOUT));
                self.busy_until = (t + a.end_gcd).max(cast_at + a.lockout);
                self.off_gcd_until = self.off_gcd_until.min(off_gcd_end);
                used = true;
            } else if a.channel == 0.0 && a.end_gcd > 0.0 {
                // its own effect's end sets a GlobalCooldown (Raptus' challenge spin: 3s)
                self.busy_until = self.busy_until.max(t + a.end_gcd);
                used = true;
            }
        }
        used
    }

    /// The log says the cast or channel of `ability_id` ended early (failed, interrupted, canceled): no
    /// cooldown starts and it is ready `retry` seconds after its start. The hold its cast set stays: the
    /// GlobalCooldown is set when the cast starts
    pub(crate) fn on_failed(&mut self, t: f64, ability_id: i64) -> bool {
        self.by_id
            .get(&ability_id)
            .copied()
            .is_some_and(|i| self.fail(t, i, JITTER))
    }

    /// The player the NPC targeted when it last cast died: a cast whose cooldown comes from an effect
    /// on its target fails with it. The shot's own kill is logged a moment after the channel ends
    pub(crate) fn on_target_death(&mut self, t: f64) -> bool {
        let mut failed = false;
        for i in 0..self.abilities.len() {
            failed |= self.src(i).fails_on_target_death && self.fail(t, i, TARGET_DEATH_SLACK);
        }
        failed
    }

    fn fail(&mut self, t: f64, i: usize, slack: f64) -> bool {
        let a = self.src(i);
        let (Some(retry), Some(start)) = (a.retry, self.last_cast[i]) else {
            return false;
        };
        if t > start + a.cast + a.channel + slack || self.failed.is_some_and(|(j, _)| j == i) {
            return false;
        }
        let ready = start + retry;
        self.ready_at[i] = Some(ready);
        self.failed = Some((i, ready));
        self.channeling = None;
        true
    }

    /// A stun from `t` for `secs`: no turn until it ends, and a cast still in progress is interrupted with
    /// its cooldown unused (the boss recasts as soon as the stun ends)
    fn stun(&mut self, t: f64, secs: f64) {
        for i in 0..self.abilities.len() {
            let a = self.src(i);
            if a.cast > 0.0
                && let Some(at) = self.last_cast[i]
                && t < at + a.cast - JITTER
            {
                self.ready_at[i] = Some(t);
            }
        }
        self.busy_until = self.busy_until.max(t + secs);
        self.off_gcd_until = self.off_gcd_until.max(t + secs);
        self.double_at = None;
    }

    /// Ready before the cast that starts an open-ended mode blocking it, one only a logged effect ends
    /// and forward play alone projects (Grob'thok's Roar coming off cooldown just ahead of Pipe Smash):
    /// which of the two takes the turn is unknown
    fn races_mode(&mut self, index: usize, now: f64, hp: f64) -> bool {
        let block = &self.abilities[index].block;
        let casters: Vec<i64> = (self.data.tag_effects.iter().enumerate())
            .filter(|&(k, e)| {
                e.ended_by.is_some()
                    && self.tag_fx[k].duration <= 0.0
                    && self.active[k].is_none()
                    && self.tag_fx[k].tags.iter().any(|t| block.contains(t))
            })
            .filter_map(|(_, e)| e.cast)
            .collect();
        let ready = self.ready(index, now, hp);
        casters.into_iter().any(|id| {
            let caster = self.by_id.get(&id).copied();
            caster
                .and_then(|i| self.predict_at(i, now, hp))
                .and_then(|p| p.time)
                .is_some_and(|start| ready < start)
        })
    }

    // ─── Prediction ──────────────────────────────────────────────────────────

    /// When the NPC can pick its next turn: its lockout, or the end of an open barrage window while
    /// the stage still allows the barrage
    fn free_at(&self) -> f64 {
        match self.barrage {
            Some((end, b)) if allowed(self.src(b), self.stage) => self.busy_until.max(end + hold(self.src(b))),
            _ => self.busy_until,
        }
    }

    /// An ability with no GCD field in the data waits out a cast or channel but no GCD longer than the
    /// default (Ruugar's Land Mine 1.7-6.0s into Hostage's 8s lockout, while Dart and Jet Boost wait 8.0)
    fn free_for(&self, a: &AbilityData) -> f64 {
        match self.barrage {
            Some((_, b)) if allowed(self.src(b), self.stage) => self.free_at(),
            _ if a.off_gcd => self.off_gcd_until,
            _ => self.free_at(),
        }
    }

    /// Future stage changes and cooldown steps (when, rule, step), firing pending rules with the current HP
    fn schedule(&self, hp: f64) -> (Vec<(f64, u8)>, Vec<(f64, usize, usize)>) {
        let (mut stages, mut sets) = (Vec::new(), Vec::new());
        let mut queue = self.pending.clone();
        while !queue.is_empty() {
            let (when, seq, item) = queue.remove(0);
            match item {
                Pending::Stage(stage) => stages.push((when, stage)),
                Pending::Set(rule, step) => sets.push((when, rule, step)),
                Pending::Fire(index) => {
                    let rule = &self.data.rules[index];
                    if rule.on.hp.is_none_or(|test| test.passes(hp)) {
                        let mut t = when;
                        for (k, step) in rule.steps.iter().enumerate() {
                            let item = match step {
                                Step::Wait { wait } => {
                                    t += wait;
                                    continue;
                                }
                                Step::Stage { stage } => Pending::Stage(*stage),
                                Step::Cooldowns { .. }
                                | Step::AtLeast { .. }
                                | Step::OneOf { .. }
                                | Step::Reset { .. } => Pending::Set(index, k),
                            };
                            insert_sorted(&mut queue, (t, seq, item));
                        }
                    }
                }
            }
        }
        (stages, sets)
    }

    fn stage_at(&self, timeline: &[(f64, u8)], t: f64) -> u8 {
        timeline
            .iter()
            .take_while(|(when, _)| *when <= t)
            .last()
            .map_or(self.stage, |s| s.1)
    }

    fn ready(&self, index: usize, now: f64, hp: f64) -> f64 {
        let a = self.src(index);
        let last = self.last_cast[index];
        if let Some(req) = &a.requires {
            // usable only while the gate ability's effect is up: the gate paces it, not its own cooldown
            let gate = self.by_id.get(&req.ability).copied();
            let opened = gate.and_then(|g| self.last_cast[g]);
            // its cooldown group still holds it, unless the gate is a member (its own cast would close the
            // window it opens: Corruptor Zero). Tyrans: a marker inside the Inferno group lock never casts
            let group = match gate {
                Some(g) if a.group_cd > 0.0 && self.src(g).group != a.group => self.group_free[index],
                _ => f64::NEG_INFINITY,
            };
            let base = now.max(self.free_at()).max(group);
            if let Some(opened) = opened
                && opened + req.window > base
                && last.is_none_or(|used| used < opened)
            {
                return base.max(opened);
            }
            return gate.map_or(f64::INFINITY, |g| {
                (self.ready(g, now, hp) + hold(self.src(g))).max(group)
            });
        }
        if a.hp.is_some_and(|test| !test.passes(hp)) {
            return f64::INFINITY;
        }
        let off_cooldown = match self.ready_at[index] {
            Some(at) if at.is_infinite() => return at,
            Some(at) => at,
            // enabled only by another ability's reset: locked until seen. An opener is ready in its stage until used
            None if last.is_none() && a.cd >= SCRIPTED_CD && !self.abilities[index].opener => return f64::INFINITY,
            None => last.map_or(now, |t| t + a.cast + a.cd),
        }
        .max(self.group_free[index]);
        let t = self.mode_ready(index, now.max(self.free_for(a)).max(off_cooldown));
        if t.is_finite() {
            self.mode_ready(index, self.past_switches(t))
        } else {
            t
        }
    }

    /// A rival that goes first and whose cast puts on a tag blocking the ability moves it to the end of
    /// that tag (Bulo's Scatter setup: 11s of only the cone, so Lifters come after it)
    fn rival_locks(&self, index: usize, mut slot: f64, now: f64, hp: f64, timeline: &[(f64, u8)]) -> f64 {
        let block = &self.abilities[index].block;
        if block.is_empty() {
            return slot;
        }
        let a = self.src(index);
        for _ in 0..4 {
            let mut moved = false;
            for &r in &self.pushers {
                let rival = self.src(r);
                if r == index || rival.prio.is_none() || !pushes(rival, a, hp) {
                    continue;
                }
                let at = self.ready(r, now, hp);
                if at.is_infinite() || !allowed(rival, self.stage_at(timeline, at)) {
                    continue;
                }
                if !(at < slot - JITTER || (at <= slot && rival.prio > a.prio && !is_off_gcd(a))) {
                    continue;
                }
                for (i, e) in self.data.tag_effects.iter().enumerate() {
                    let fx = &self.tag_fx[i];
                    if e.cast == Some(rival.id) && fx.duration > 0.0 && fx.tags.iter().any(|t| block.contains(t)) {
                        let end = at + e.offset + fx.duration;
                        if end > slot {
                            slot = self.mode_ready(index, end);
                            moved = true;
                        }
                    }
                }
            }
            if !moved {
                break;
            }
        }
        slot
    }

    /// When the ability comes next, as known at `now`. None = not an ability this model predicts.
    pub(crate) fn predict(&mut self, ability_id: i64, now: f64, hp: f64) -> Option<Prediction> {
        let index = *self.by_id.get(&ability_id)?;
        if !self.abilities[index].candidate {
            return None;
        }
        // behind an open-ended wait, logged or projected by forward play: not possible until its ending
        // effect (the bar returns on a trigger); ready before the projected wait starts: unknown
        let prediction = self.predict_at(index, now, hp)?;
        (prediction.time.is_some() || !self.races_mode(index, now, hp)).then_some(prediction)
    }

    fn predict_at(&mut self, index: usize, now: f64, hp: f64) -> Option<Prediction> {
        let (timeline, sets) = self.schedule(hp);
        if let Some(played) = self.play_forward(index, now, hp, &timeline, &sets) {
            return Some(played);
        }
        let a = self.src(index);
        let mut ready = self.ready(index, now, hp);
        if ready.is_infinite() {
            return Some(IMPOSSIBLE);
        }
        if !allowed(a, self.stage_at(&timeline, ready)) {
            match timeline
                .iter()
                .find(|(when, stage)| *when > ready && a.stages.contains(stage))
            {
                Some((when, _)) => ready = *when,
                None => return Some(IMPOSSIBLE),
            }
        }
        let mut slot = ready;
        // off-GCD abilities go first at a pick: only off-GCD rivals push them
        let competes = |rival: &AbilityData| pushes(rival, a, hp) && (!is_off_gcd(a) || is_off_gcd(rival));
        // a real cast before it (not an instant like Revan's pool spawner) sets the moment of its turn
        let mut after_cast = false;
        for &h in &self.pushers {
            let rival = self.src(h);
            if !competes(rival) {
                continue;
            }
            let at = self.ready(h, now, hp);
            if rival.prio > a.prio && allowed(rival, self.stage_at(&timeline, slot)) && at <= slot {
                // a rival still on its cooldown has a known turn: if that starts before the ability is ready
                // it only pushes by the part of its hold past that moment, none when done by then. One off
                // cooldown but not cast is held back by something unseen: it goes first (Force Wield)
                let cooling = self.last_cast[h].is_some_and(|t| t + rival.cast + rival.cd > now + JITTER);
                let push = if cooling {
                    (at + hold(rival) - at.max(ready)).max(0.0)
                } else {
                    hold(rival)
                };
                slot += push;
                after_cast |= push > 0.0 && hold(rival) >= INSTANT_HOLD;
                // then the group it shares is on cooldown
                if rival.group_cd > 0.0 && rival.group == a.group {
                    slot = slot.max(self.ready(h, now, hp) + rival.cast + rival.group_cd);
                }
            }
        }
        let slot = self.rival_locks(index, slot, now, hp, &timeline);
        let stage = self.stage_at(&timeline, slot);
        // a rival's lock can run into a mode with no end (Voided's barrier into Raptus' challenge window)
        if !slot.is_finite() || !allowed(a, stage) {
            return Some(IMPOSSIBLE);
        }
        // In an idle gap the NPC swings its filler, so a higher-priority rival ready within one swing
        // may go first: a near tie (Revan after Force Bond: Overcharge or Trail of Agony)
        let tied = !after_cast
            && slot > self.free_at() + TIE_EPS
            && self
                .fillers
                .iter()
                .find(|&&f| allowed(self.src(f), stage))
                .is_some_and(|&f| {
                    let swing = hold(self.src(f));
                    self.pushers.iter().any(|&r| {
                        let rival = self.src(r);
                        let at = self.ready(r, now, hp);
                        rival.prio > a.prio
                            && competes(rival)
                            && allowed(rival, stage)
                            && at > slot
                            && at <= slot + swing
                    })
                });
        let contested = a.chance < 100
            || self.pushers.iter().any(|&r| {
                let rival = self.src(r);
                r != index
                    && competes(rival)
                    && rival.prio == a.prio
                    && allowed(rival, stage)
                    && self.ready(r, now, hp) <= slot
                    // its mode allows it at the slot
                    && self.mode_ready(r, slot) == slot
            });
        Some(Prediction {
            time: Some((slot * 1000.0).round() / 1000.0),
            contested,
            tied,
            rivals: 0,
        })
    }
}

/// An ability with a health test pushes when the test passes now (Revan's Force Wield, below 96%,
/// goes before Trail of Agony); otherwise only the members of its own cooldown group.
fn pushes(rival: &AbilityData, a: &AbilityData, hp: f64) -> bool {
    rival.hp.is_none_or(|test| test.passes(hp)) || (rival.group_cd > 0.0 && rival.group == a.group)
}
