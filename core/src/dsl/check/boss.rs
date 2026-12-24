use std::collections::HashMap;
use std::path::Path;

use super::Problem;
use super::finding::{Finding, Spot};
use super::place::Place;
use super::reference::{Kind, Known};
use super::trigger::TriggerCheck;
use crate::dsl::definition::{infer_group_size_from_difficulties, strip_group_size_suffix};
use crate::dsl::{
    BossEncounterDefinition, BossTimerDefinition, ChallengeCondition, ChallengeDefinition, CounterDefinition,
    EffectSelector, EntityDefinition, PhaseDefinition, Trigger,
};

/// The checks that need no file: what a loaded boss can never do as written
pub(crate) fn validate_boss(def: &BossEncounterDefinition, file: &Path) -> Vec<Problem> {
    check_boss(def, 0, Known(Some(def)))
        .into_iter()
        .map(|finding| finding.into_problem(file, None))
        .collect()
}

/// `known` is the boss its ids refer to: itself, or for an overlay the merged one
pub(super) fn check_boss(boss: &BossEncounterDefinition, index: usize, known: Known) -> Vec<Finding> {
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

/// Left to the loader for a loaded boss: it refuses the file, or fixes the timer when an overlay caused it
pub(super) fn dynamic_timers(boss: &BossEncounterDefinition, index: usize) -> Vec<Finding> {
    let spot = Spot::new(&boss.id, "boss", index);
    let conflicts = boss.dynamic_timer_conflicts().into_iter();
    conflicts
        .map(|id| {
            let index = boss.timers.iter().position(|t| t.id == id).unwrap_or_default();
            let message = "`wait_for_ability` may not drive phases, counters, conditions or other timers, nor start or \
                           end on other timers. The whole file is refused";
            spot.item("timer", index, "timer", id).error("dynamic-timer", message)
        })
        .collect()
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
            for (i, effect) in stacks.effects.iter().enumerate() {
                if let EffectSelector::Name(name) = effect {
                    let message = format!("only ids are counted here, `{name}` is not");
                    self.out.push(effects.at(i).error("needs-id", message));
                }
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
        if timer.group_size.is_none() && sizes_change_meaning(&timer.difficulties) {
            let message = "a timer reads the difficulties and the group sizes of this list apart, so mixed sizes match \
                           other difficulties than written; use one size, `group_size` or two timers";
            out.push(spot.key("difficulties").warning("mixed-sizes", message));
        }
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
                ChallengeCondition::BossHpRange { .. } => {
                    let message = "with several NPCs this may read the health of the wrong one; use a phase";
                    out.push(spot.warning("unreliable", message));
                }
                ChallengeCondition::Ability { .. } | ChallengeCondition::Effect { .. } => {}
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
pub(super) fn repeated(ids: &[&str]) -> Vec<usize> {
    let mut first = HashMap::new();
    (0..ids.len())
        .filter(|&i| *first.entry(ids[i]).or_insert(i) != i)
        .collect()
}

/// Whether the engine's reading of a timer's list (all difficulties, one common size) differs from the list
fn sizes_change_meaning(difficulties: &[String]) -> bool {
    let size = infer_group_size_from_difficulties(difficulties);
    let bases: Vec<&str> = difficulties.iter().map(|d| strip_group_size_suffix(d)).collect();
    [8, 16].into_iter().any(|group| {
        bases.iter().any(|base| {
            let written = difficulties
                .iter()
                .any(|d| d == base || *d == format!("{base}_{group}"));
            written != size.is_none_or(|s| s == group)
        })
    })
}
