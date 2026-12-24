use super::finding::{Finding, Spot};
use super::place::Place;
use super::reference::{Kind, Known};
use crate::dsl::Trigger;

pub(super) struct TriggerCheck<'a> {
    pub place: Place,
    pub known: Known<'a>,
    /// An effect started by its `refresh_abilities` alone
    pub may_be_empty: bool,
}

impl<'a> TriggerCheck<'a> {
    pub(super) fn new(place: Place, known: Known<'a>) -> Self {
        Self {
            place,
            known,
            may_be_empty: false,
        }
    }

    pub(super) fn run(&self, trigger: &Trigger, spot: &Spot, out: &mut Vec<Finding>) {
        self.visit(trigger, spot, None, out);
    }

    fn visit(&self, trigger: &Trigger, spot: &Spot, branches: Option<&[Trigger]>, out: &mut Vec<Finding>) {
        if !self.can_fire(trigger, branches) {
            let message = format!(
                "`{}` never fires {}{}",
                trigger.type_name(),
                self.place,
                self.instead(trigger)
            );
            out.push(match branches {
                Some(_) => spot.warning("never-fires", message),
                None => spot.error("never-fires", message),
            });
            return;
        }
        if let Trigger::AnyOf { conditions } = trigger {
            let spot = spot.key("conditions");
            if conditions.is_empty() {
                out.push(spot.error("empty-list", "an empty list never fires"));
            }
            for (i, branch) in conditions.iter().enumerate() {
                self.visit(branch, &spot.at(i), Some(conditions), out);
            }
            return;
        }
        if self.place == Place::TimerCancel && matches!(trigger, Trigger::CombatStart) {
            out.push(spot.error(
                "cancels-at-once",
                "`combat_start` cancels the timer as soon as it starts",
            ));
        }
        self.empty_list(trigger, spot, branches.is_some(), out);
        self.ignored(trigger, spot, branches.is_some(), out);
        self.references(trigger, spot, out);
    }

    /// A `damage_dealt` beside a `damage_taken` does start a timer: the list is looked up by either and matched whole
    fn can_fire(&self, trigger: &Trigger, branches: Option<&[Trigger]>) -> bool {
        self.place.can_fire(trigger)
            || (self.place == Place::TimerStart
                && matches!(trigger, Trigger::DamageDealt { .. })
                && branches.is_some_and(|b| b.iter().any(|t| matches!(t, Trigger::DamageTaken { .. }))))
    }

    fn instead(&self, trigger: &Trigger) -> &'static str {
        match (self.place, trigger) {
            (Place::TimerStart, Trigger::DamageDealt { .. }) => "; use `damage_taken` with a `source`",
            (Place::TimerStart | Place::TimerCancel, Trigger::BossHpAbove { .. }) => {
                "; start a phase with it and use `phase_entered`"
            }
            (Place::CounterChange, Trigger::CombatStart) => "; use `initial_value`",
            (Place::Effect, Trigger::AnyOf { .. }) => "; list all ids in one trigger",
            _ => "",
        }
    }

    // ───────────────────────────────────────────────────────────────────────
    // Empty lists
    // ───────────────────────────────────────────────────────────────────────

    fn empty_list(&self, trigger: &Trigger, spot: &Spot, in_any_of: bool, out: &mut Vec<Finding>) {
        let Some(field) = empty_field(trigger) else { return };
        // Phases, counters and victory never look at the selector
        let any_npc_target = matches!(
            self.place,
            Place::PhaseStart
                | Place::PhaseEnd
                | Place::CounterChange
                | Place::CounterReset
                | Place::Victory
                | Place::EncounterStart
        );
        let never = match (self.place, trigger) {
            (Place::Effect, _) => true,
            (Place::EffectModifier, _) => {
                matches!(trigger, Trigger::EffectApplied { .. } | Trigger::EffectRemoved { .. })
            }
            (_, Trigger::TargetSet { .. }) => !any_npc_target,
            (_, trigger) => matches!(
                trigger,
                Trigger::AbilityCast { .. }
                    | Trigger::EffectApplied { .. }
                    | Trigger::EffectRemoved { .. }
                    | Trigger::HealingTaken { .. }
                    | Trigger::NpcAppears { .. }
            ),
        };
        if never {
            if self.may_be_empty {
                return;
            }
            let message = format!("without `{field}` this never fires");
            out.push(match in_any_of {
                true => spot.warning("empty-list", message),
                false => spot.error("empty-list", message),
            });
            return;
        }
        let anything = match trigger {
            _ if self.place == Place::EffectModifier || is_narrowed(trigger) => return,
            Trigger::DamageTaken { .. } | Trigger::DamageDealt { .. } => "any hit",
            Trigger::ThreatModified { .. } => "any change of threat",
            Trigger::EntityDeath { .. } => "any death, players included",
            Trigger::TargetSet { .. } => "any change of target",
            Trigger::BossHpBelow { .. } | Trigger::BossHpAbove { .. } => match self.known.0 {
                Some(boss) if boss.entities.len() > 1 => "any entity of this boss",
                _ => return,
            },
            _ => return,
        };
        let message = format!("without `{field}` this fires on {anything}");
        out.push(spot.warning("empty-list", message));
    }

    // ───────────────────────────────────────────────────────────────────────
    // Fields this place does not look at
    // ───────────────────────────────────────────────────────────────────────

    fn ignored(&self, trigger: &Trigger, spot: &Spot, in_any_of: bool, out: &mut Vec<Finding>) {
        let source = trigger.source_filter().is_some_and(|f| !f.is_any());
        let target = trigger.target_filter().is_some_and(|f| !f.is_any());
        let position = !trigger.position_constraints().is_empty();
        let is_target_set = matches!(trigger, Trigger::TargetSet { .. });

        let mut ignore = |field: &'static str, why: &str| {
            let message = format!("ignored {}{why}", self.place);
            out.push(spot.key(field).warning("ignored-field", message));
        };
        let (skips_source, skips_target, skips_position, why) = match self.place {
            Place::TimerStart | Place::TimerCancel if in_any_of => (true, true, true, " inside an `any_of`"),
            Place::TimerCancel => (false, is_target_set, false, ""),
            Place::Shield => (true, true, true, ""),
            Place::Effect => (false, false, true, ""),
            Place::EffectModifier => (true, true, true, ", which is always about the holder"),
            _ => (false, false, false, ""),
        };
        if source && skips_source {
            ignore("source", why);
        }
        if target && skips_target {
            ignore("target", why);
        }
        if position && skips_position {
            ignore("position", why);
        }
        if let Trigger::DamageTaken { mitigation, .. } = trigger
            && self.place == Place::Effect
            && !mitigation.is_empty()
        {
            ignore("mitigation", "");
        }
        if let Trigger::TargetSet { selector, .. } = trigger
            && !selector.is_empty()
            && !matches!(self.place, Place::TimerStart | Place::TimerCancel | Place::Shield)
        {
            ignore("selector", ", so it fires when anyone changes target");
        }
    }

    // ───────────────────────────────────────────────────────────────────────
    // References
    // ───────────────────────────────────────────────────────────────────────

    fn references(&self, trigger: &Trigger, spot: &Spot, out: &mut Vec<Finding>) {
        let known = self.known;
        if let Some(source) = trigger.source_filter() {
            known.filter(source, &spot.key("source"), out);
        }
        if let Some(target) = trigger.target_filter() {
            known.filter(target, &spot.key("target"), out);
        }
        match trigger {
            Trigger::PhaseEntered { phase_id } | Trigger::PhaseEnded { phase_id } => {
                known.id(Kind::Phase, phase_id, &spot.key("phase_id"), out);
            }
            Trigger::CounterReaches { counter_id, .. } | Trigger::CounterChanges { counter_id } => {
                known.id(Kind::Counter, counter_id, &spot.key("counter_id"), out);
            }
            Trigger::TimerExpires { timer_id }
            | Trigger::TimerStarted { timer_id }
            | Trigger::TimerCanceled { timer_id } => {
                known.id(Kind::Timer, timer_id, &spot.key("timer_id"), out);
            }
            Trigger::BossHpBelow { selector, .. }
            | Trigger::BossHpAbove { selector, .. }
            | Trigger::NpcAppears { selector, .. }
            | Trigger::EntityDeath { selector, .. }
            | Trigger::TargetSet { selector, .. } => {
                known.selectors(selector, &spot.key("selector"), out);
            }
            _ => {}
        }
    }
}

/// The trigger's list of what to match, when it is empty
fn empty_field(trigger: &Trigger) -> Option<&'static str> {
    let (field, is_empty) = match trigger {
        Trigger::AbilityCast { abilities, .. }
        | Trigger::DamageTaken { abilities, .. }
        | Trigger::DamageDealt { abilities, .. }
        | Trigger::HealingTaken { abilities, .. }
        | Trigger::HealingDealt { abilities, .. }
        | Trigger::ThreatModified { abilities, .. } => ("abilities", abilities.is_empty()),
        Trigger::EffectApplied { effects, .. } | Trigger::EffectRemoved { effects, .. } => {
            ("effects", effects.is_empty())
        }
        Trigger::BossHpBelow { selector, .. }
        | Trigger::BossHpAbove { selector, .. }
        | Trigger::NpcAppears { selector, .. }
        | Trigger::EntityDeath { selector, .. }
        | Trigger::TargetSet { selector, .. } => ("selector", selector.is_empty()),
        _ => return None,
    };
    is_empty.then_some(field)
}

/// Limited by something other than its list
fn is_narrowed(trigger: &Trigger) -> bool {
    let limits = |filter: Option<&crate::dsl::EntityFilter>| filter.is_some_and(|f| !f.is_any());
    limits(trigger.source_filter())
        || limits(trigger.target_filter())
        || !trigger.position_constraints().is_empty()
        || match trigger {
            Trigger::DamageTaken { mitigation, .. } | Trigger::DamageDealt { mitigation, .. } => !mitigation.is_empty(),
            Trigger::ThreatModified { threat_value, .. } => threat_value.is_some(),
            _ => false,
        }
}
