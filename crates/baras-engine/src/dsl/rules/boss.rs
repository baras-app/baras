use std::collections::HashMap;
use std::path::Path;

use super::Problem;
use super::finding::{Finding, Spot};
use super::place::Place;
use super::reference::{Kind, Known};
use super::suggest::hint;
use super::trigger::TriggerCheck;
use crate::dsl::{
    BossEncounterDefinition, BossTimerDefinition, ChallengeCondition, ChallengeDefinition, CounterDefinition,
    EncounterItemKind, EntityDefinition, PhaseDefinition, Trigger,
};

/// The checks that need no file: what a loaded boss can never do as written
pub(crate) fn validate_boss(def: &BossEncounterDefinition, file: &Path) -> Vec<Problem> {
    check_boss(def, 0, Known(Some(def)))
        .into_iter()
        .map(|finding| finding.into_problem(file, None))
        .collect()
}

/// `known` is the boss its ids refer to: the one all files of its area make together
pub(crate) fn check_boss(boss: &BossEncounterDefinition, index: usize, known: Known) -> Vec<Finding> {
    let mut check = BossCheck { known, out: Vec::new() };
    let spot = Spot::new(&boss.id, "boss", index);
    check.boss(boss, &spot);
    for (i, entity) in boss.entities.iter().enumerate() {
        check.entity(entity, &spot.item("entities", i, "entity", &entity.name));
    }
    for (i, phase) in boss.phases.iter().enumerate() {
        check.phase(phase, &spot.item("phases", i, "phase", &phase.id));
    }
    for (i, counter) in boss.counters.iter().enumerate() {
        check.counter(counter, &spot.item("counters", i, "counter", &counter.id));
    }
    for (i, timer) in boss.timers.iter().enumerate() {
        check.timer(timer, &spot.item("timer", i, "timer", &timer.id));
    }
    for (i, challenge) in boss.challenges.iter().enumerate() {
        check.challenge(challenge, &spot.item("challenges", i, "challenge", &challenge.id));
    }
    check.duplicates(boss, &spot);
    check.out
}

/// The timer manager makes such a timer a fixed one. `in_file` holds what the file under check names of `boss`, and only
/// what it causes is reported, on the item that does
pub(crate) fn dynamic_timers(
    boss: &BossEncounterDefinition,
    in_file: &BossEncounterDefinition,
    index: usize,
) -> Vec<Finding> {
    let boss_spot = Spot::new(&boss.id, "boss", index);
    let conflicts = boss.dynamic_timer_conflicts();
    let mut out = Vec::new();
    for id in conflicts {
        let message = format!(
            "`{id}` runs as a fixed timer: with `wait_for_ability` it may not drive phases, counters, conditions or \
             other timers, nor start or end on other timers"
        );
        let mut report = |list, kind: EncounterItemKind, at: usize, item: &str| {
            let mut without = boss.clone();
            without.remove_item(kind, item);
            if !without.dynamic_timer_conflicts().contains(&id) {
                out.push(
                    boss_spot
                        .item(list, at, kind.as_str(), item)
                        .error("dynamic-timer", &message),
                );
            }
        };
        for (i, phase) in in_file.phases.iter().enumerate() {
            report("phases", EncounterItemKind::Phase, i, &phase.id);
        }
        for (i, counter) in in_file.counters.iter().enumerate() {
            report("counters", EncounterItemKind::Counter, i, &counter.id);
        }
        for (i, timer) in in_file.timers.iter().enumerate() {
            report("timer", EncounterItemKind::Timer, i, &timer.id);
        }
    }
    out
}

struct BossCheck<'a> {
    known: Known<'a>,
    out: Vec<Finding>,
}

impl BossCheck<'_> {
    fn trigger(&mut self, place: Place, trigger: &Trigger, spot: &Spot) {
        TriggerCheck::new(place, self.known).run(trigger, spot, &mut self.out);
    }

    fn boss(&mut self, boss: &BossEncounterDefinition, spot: &Spot) {
        if let Some(trigger) = &boss.encounter_trigger {
            self.trigger(Place::EncounterStart, trigger, &spot.key("encounter_trigger"));
        }
        if let Some(trigger) = &boss.victory_trigger {
            self.trigger(Place::Victory, trigger, &spot.key("victory_trigger"));
        }
        if boss.hold_combat_until_victory && boss.victory_trigger.is_none() {
            let message = "without a `victory_trigger` the pull is never released";
            self.out
                .push(spot.key("hold_combat_until_victory").error("missing-field", message));
        }
        self.known
            .conditions(&boss.victory_conditions, &spot.key("victory_conditions"), &mut self.out);
        for (i, map) in boss.maps.iter().enumerate() {
            let spot = spot.key("maps").at(i).key("phases");
            self.known.ids(Kind::Phase, &map.phases, &spot, &mut self.out);
        }
    }

    fn entity(&mut self, entity: &EntityDefinition, spot: &Spot) {
        if entity.ids.is_empty() {
            let others = self.known.0.into_iter().flat_map(|boss| &boss.entities);
            let names = others.map(|e| e.name.as_str()).filter(|name| *name != entity.name);
            let message = format!(
                "without `ids` it is never found in the fight{}",
                hint(&entity.name, names)
            );
            self.out.push(spot.warning("never-fires", message));
        }
        for (i, marker) in entity.hp_markers.iter().enumerate() {
            let spot = spot.key("hp_markers").at(i).key("conditions");
            self.known.conditions(&marker.conditions, &spot, &mut self.out);
        }
        for (i, shield) in entity.shields.iter().enumerate() {
            let spot = spot.key("shields").at(i);
            self.trigger(Place::Shield, &shield.start_trigger, &spot.key("start_trigger"));
            self.trigger(Place::Shield, &shield.end_trigger, &spot.key("end_trigger"));
        }
    }

    fn phase(&mut self, phase: &PhaseDefinition, spot: &Spot) {
        self.trigger(Place::PhaseStart, &phase.start_trigger, &spot.key("start_trigger"));
        if let Some(trigger) = &phase.end_trigger {
            self.trigger(Place::PhaseEnd, trigger, &spot.key("end_trigger"));
        }
        let (known, out) = (self.known, &mut self.out);
        if let Some(id) = &phase.preceded_by {
            known.id(Kind::Phase, id, &spot.key("preceded_by"), out);
        }
        known.conditions(&phase.conditions, &spot.key("conditions"), out);
        known.counter_condition(phase.counter_condition.as_ref(), spot, out);
        known.ids(Kind::Counter, &phase.resets_counters, &spot.key("resets_counters"), out);
    }

    fn counter(&mut self, counter: &CounterDefinition, spot: &Spot) {
        if let Some(stacks) = &counter.track_effect_stacks {
            let spot = spot.key("track_effect_stacks");
            self.known.filter(&stacks.target, &spot.key("target"), &mut self.out);
            let effects = spot.key("effects");
            if stacks.effects.is_empty() {
                self.out
                    .push(effects.error("empty-list", "without effects the counter stays at 0"));
            }
            return;
        }
        self.trigger(Place::CounterChange, &counter.increment_on, &spot.key("increment_on"));
        if let Some(trigger) = &counter.decrement_on {
            self.trigger(Place::CounterChange, trigger, &spot.key("decrement_on"));
        }
        self.trigger(Place::CounterReset, &counter.reset_on, &spot.key("reset_on"));
    }

    fn timer(&mut self, timer: &BossTimerDefinition, spot: &Spot) {
        self.trigger(Place::TimerStart, &timer.trigger, &spot.key("trigger"));
        if let Some(trigger) = &timer.cancel_trigger {
            self.trigger(Place::TimerCancel, trigger, &spot.key("cancel_trigger"));
        }
        let (known, out) = (self.known, &mut self.out);
        known.conditions(&timer.conditions, &spot.key("conditions"), out);
        known.ids(Kind::Phase, &timer.phases, &spot.key("phases"), out);
        known.counter_condition(timer.counter_condition.as_ref(), spot, out);
        if let Some(id) = &timer.chains_to {
            known.id(Kind::Timer, id, &spot.key("chains_to"), out);
        }
        known.ids(Kind::Timer, &timer.moves_timer, &spot.key("moves_timer"), out);
    }

    fn challenge(&mut self, challenge: &ChallengeDefinition, spot: &Spot) {
        let (known, out) = (self.known, &mut self.out);
        for (i, condition) in challenge.conditions.iter().enumerate() {
            let spot = spot.key("conditions").at(i);
            match condition {
                ChallengeCondition::Phase { phase_ids } => {
                    known.ids(Kind::Phase, phase_ids, &spot.key("phase_ids"), out);
                }
                ChallengeCondition::Counter { counter_id, .. } => {
                    known.id(Kind::Counter, counter_id, &spot.key("counter_id"), out);
                }
                ChallengeCondition::Source { matcher } | ChallengeCondition::Target { matcher } => {
                    known.filter(matcher, &spot.key("match"), out);
                }
                ChallengeCondition::BossHpRange { .. }
                | ChallengeCondition::Ability { .. }
                | ChallengeCondition::Effect { .. } => {}
            }
        }
    }

    fn duplicates(&mut self, boss: &BossEncounterDefinition, spot: &Spot) {
        let ids = |ids: Vec<&str>, list: &'static str, kind: &str, out: &mut Vec<Finding>| {
            for index in repeated(&ids) {
                let message = format!("another {kind} of this boss has the same id");
                out.push(spot.item(list, index, kind, ids[index]).error("duplicate-id", message));
            }
        };
        let out = &mut self.out;
        ids(
            boss.phases.iter().map(|p| p.id.as_str()).collect(),
            "phases",
            "phase",
            out,
        );
        ids(
            boss.counters.iter().map(|c| c.id.as_str()).collect(),
            "counters",
            "counter",
            out,
        );
        ids(
            boss.timers.iter().map(|t| t.id.as_str()).collect(),
            "timer",
            "timer",
            out,
        );
        ids(
            boss.challenges.iter().map(|c| c.id.as_str()).collect(),
            "challenges",
            "challenge",
            out,
        );
    }
}

/// Indexes of the ids already seen before them
pub(crate) fn repeated(ids: &[&str]) -> Vec<usize> {
    let mut first = HashMap::new();
    (0..ids.len())
        .filter(|&i| *first.entry(ids[i]).or_insert(i) != i)
        .collect()
}
