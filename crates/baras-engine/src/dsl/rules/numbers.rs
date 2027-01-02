//! Numbers no definition may hold: a bar that lasts NaN or minus five seconds would end the program at the pull

use super::finding::{Finding, Spot};
use crate::dsl::seconds::MAX_SECS;
use crate::dsl::{BossEncounterDefinition, Condition, DslError, Trigger};
use baras_types::EffectDefinition;

pub(crate) struct BadNumber {
    spot: Spot,
    value: f32,
}

impl BadNumber {
    fn reason(&self) -> &'static str {
        match self.value {
            v if !v.is_finite() => "is no usable number",
            v if v < -MAX_SECS => "is out of range",
            v if v < 0.0 => "may not be negative",
            _ => "is too large",
        }
    }

    /// `so`: what the loader does about it
    pub(crate) fn finding(&self, so: &str) -> Finding {
        let message = format!("{} {}, {so}", self.value, self.reason());
        self.spot.error("bad-number", message)
    }
}

impl From<BadNumber> for DslError {
    fn from(bad: BadNumber) -> Self {
        Self::BadNumber {
            value: bad.value,
            reason: bad.reason(),
            field: bad.spot.field(),
            item: bad.spot.item_name().to_string(),
        }
    }
}

fn refuse(bad: Vec<BadNumber>) -> Result<(), DslError> {
    bad.into_iter().next().map_or(Ok(()), |first| Err(first.into()))
}

pub(crate) fn refuse_bad_bosses(bosses: &[BossEncounterDefinition]) -> Result<(), DslError> {
    bosses
        .iter()
        .enumerate()
        .try_for_each(|(i, boss)| refuse(in_boss(boss, i)))
}

pub(crate) fn refuse_bad_effects(effects: &[EffectDefinition]) -> Result<(), DslError> {
    effects
        .iter()
        .enumerate()
        .try_for_each(|(i, effect)| refuse(in_effect(effect, i)))
}

pub(crate) fn in_boss(boss: &BossEncounterDefinition, index: usize) -> Vec<BadNumber> {
    let mut check = Numbers::default();
    let spot = Spot::new(&boss.id, "boss", index);
    check.seconds(
        boss.encounter_trigger_fallback_secs,
        &spot,
        "encounter_trigger_fallback_secs",
    );
    check.triggers(&boss.encounter_trigger, &spot, "encounter_trigger");
    check.triggers(&boss.victory_trigger, &spot, "victory_trigger");
    check.conditions(&boss.victory_conditions, &spot.key("victory_conditions"));
    for (i, entity) in boss.entities.iter().enumerate() {
        let spot = spot.item("entities", i, "entity", &entity.name);
        for (i, marker) in entity.hp_markers.iter().enumerate() {
            check.conditions(&marker.conditions, &spot.key("hp_markers").at(i).key("conditions"));
        }
        for (i, shield) in entity.shields.iter().enumerate() {
            let spot = spot.key("shields").at(i);
            check.triggers([&shield.start_trigger], &spot, "start_trigger");
            check.triggers([&shield.end_trigger], &spot, "end_trigger");
        }
    }
    for (i, phase) in boss.phases.iter().enumerate() {
        let spot = spot.item("phases", i, "phase", &phase.id);
        check.triggers([&phase.start_trigger], &spot, "start_trigger");
        check.triggers(&phase.end_trigger, &spot, "end_trigger");
        check.conditions(&phase.conditions, &spot.key("conditions"));
    }
    for (i, counter) in boss.counters.iter().enumerate() {
        let spot = spot.item("counters", i, "counter", &counter.id);
        check.triggers([&counter.increment_on], &spot, "increment_on");
        check.triggers(&counter.decrement_on, &spot, "decrement_on");
        check.triggers([&counter.reset_on], &spot, "reset_on");
    }
    for (i, timer) in boss.timers.iter().enumerate() {
        let spot = spot.item("timer", i, "timer", &timer.id);
        check.seconds(timer.duration_secs, &spot, "duration_secs");
        check.seconds(timer.show_at_secs, &spot, "show_at_secs");
        check.seconds(timer.alert_countdown_secs, &spot, "alert_countdown_secs");
        check.seconds(timer.retrigger_lockout_secs, &spot, "retrigger_lockout_secs");
        check.seconds(timer.window_gcds, &spot, "window_gcds");
        check.triggers([&timer.trigger], &spot, "trigger");
        check.triggers(&timer.cancel_trigger, &spot, "cancel_trigger");
        check.conditions(&timer.conditions, &spot.key("conditions"));
    }
    check.out
}

pub(crate) fn in_effect(effect: &EffectDefinition, index: usize) -> Vec<BadNumber> {
    let mut check = Numbers::default();
    let spot = Spot::new(&effect.id, "effect", index);
    check.seconds(effect.duration_secs, &spot, "duration_secs");
    check.seconds(effect.cooldown_ready_secs, &spot, "cooldown_ready_secs");
    check.seconds(effect.show_at_secs, &spot, "show_at_secs");
    check.seconds(effect.retrigger_lockout_secs, &spot, "retrigger_lockout_secs");
    check.conditions(&effect.conditions, &spot.key("conditions"));
    for (i, alert) in effect.alerts.iter().enumerate() {
        let spot = spot.key("alerts").at(i);
        check.seconds(alert.secs, &spot, "secs");
        check.seconds(alert.retrigger_lockout_secs, &spot, "retrigger_lockout_secs");
        check.conditions(&alert.conditions, &spot.key("conditions"));
    }
    for (i, modifier) in effect.modifiers.iter().enumerate() {
        let spot = spot.key("modifiers").at(i);
        check.signed_seconds(modifier.adjust_duration_secs, &spot, "adjust_duration_secs");
        check.seconds(modifier.retrigger_lockout_secs, &spot, "retrigger_lockout_secs");
        check.seconds(modifier.max_duration_secs, &spot, "max_duration_secs");
        check.conditions(&modifier.conditions, &spot.key("conditions"));
    }
    check.out
}

#[derive(Default)]
struct Numbers {
    out: Vec<BadNumber>,
}

impl Numbers {
    fn seconds(&mut self, value: impl Into<Option<f32>>, spot: &Spot, key: &'static str) {
        self.at_least(0.0, value.into(), spot, key);
    }

    fn signed_seconds(&mut self, value: f32, spot: &Spot, key: &'static str) {
        self.at_least(-MAX_SECS, Some(value), spot, key);
    }

    fn at_least(&mut self, min: f32, value: Option<f32>, spot: &Spot, key: &'static str) {
        if let Some(value) = value
            && !(min..=MAX_SECS).contains(&value)
        {
            self.out.push(BadNumber {
                spot: spot.key(key),
                value,
            });
        }
    }

    fn triggers<'a>(&mut self, triggers: impl IntoIterator<Item = &'a Trigger>, spot: &Spot, key: &'static str) {
        for trigger in triggers {
            self.trigger(trigger, &spot.key(key));
        }
    }

    fn trigger(&mut self, trigger: &Trigger, spot: &Spot) {
        match trigger {
            Trigger::TimeElapsed { secs } => self.seconds(*secs, spot, "secs"),
            Trigger::AnyOf { conditions } => {
                let spot = spot.key("conditions");
                for (i, branch) in conditions.iter().enumerate() {
                    self.trigger(branch, &spot.at(i));
                }
            }
            _ => {}
        }
    }

    fn conditions(&mut self, conditions: &[Condition], spot: &Spot) {
        for (i, condition) in conditions.iter().enumerate() {
            self.condition(condition, &spot.at(i));
        }
    }

    fn condition(&mut self, condition: &Condition, spot: &Spot) {
        match condition {
            // Time left is never below 0, but comparing it to less than that does no harm
            Condition::TimerTimeRemaining { value, .. } => self.signed_seconds(*value, spot, "value"),
            Condition::AbilityUsed { within_secs, .. } => self.seconds(*within_secs, spot, "within_secs"),
            Condition::Health { percent, .. } => self.seconds(*percent, spot, "percent"),
            Condition::AllOf { conditions } | Condition::AnyOf { conditions } => {
                self.conditions(conditions, &spot.key("conditions"));
            }
            Condition::Not { condition } => self.condition(condition, &spot.key("condition")),
            _ => {}
        }
    }
}
