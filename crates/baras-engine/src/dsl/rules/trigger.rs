use super::finding::{Finding, Spot};
use super::place::Place;
use super::reference::{Kind, Known};
use crate::dsl::Trigger;

pub(crate) struct TriggerCheck<'a> {
    pub place: Place,
    pub known: Known<'a>,
    /// An effect started by its `refresh_abilities` alone
    pub may_be_empty: bool,
}

impl<'a> TriggerCheck<'a> {
    pub(crate) fn new(place: Place, known: Known<'a>) -> Self {
        Self {
            place,
            known,
            may_be_empty: false,
        }
    }

    pub(crate) fn run(&self, trigger: &Trigger, spot: &Spot, out: &mut Vec<Finding>) {
        self.visit(trigger, spot, false, out);
    }

    fn visit(&self, trigger: &Trigger, spot: &Spot, in_any_of: bool, out: &mut Vec<Finding>) {
        if !self.place.can_fire(trigger) {
            let message = format!(
                "`{}` never fires {}{}",
                trigger.type_name(),
                self.place,
                self.instead(trigger)
            );
            out.push(match in_any_of {
                true => spot.warning("never-fires", message),
                false => spot.error("never-fires", message),
            });
            return;
        }
        if let Trigger::AnyOf { conditions } = trigger {
            let spot = spot.key("conditions");
            if conditions.is_empty() {
                out.push(spot.error("empty-list", "an empty list never fires"));
            }
            for (i, branch) in conditions.iter().enumerate() {
                self.visit(branch, &spot.at(i), true, out);
            }
            return;
        }
        self.empty_list(trigger, spot, in_any_of, out);
        self.ignored(trigger, spot, out);
        self.references(trigger, spot, out);
    }

    fn instead(&self, trigger: &Trigger) -> &'static str {
        match (self.place, trigger) {
            (Place::TimerCancel, Trigger::CombatStart) => ": no timer runs before the pull",
            (Place::CounterChange, Trigger::CombatStart) => "; use `initial_value`",
            _ => "",
        }
    }

    // ───────────────────────────────────────────────────────────────────────
    // Empty lists
    // ───────────────────────────────────────────────────────────────────────

    fn empty_list(&self, trigger: &Trigger, spot: &Spot, in_any_of: bool, out: &mut Vec<Finding>) {
        let Some(field) = empty_field(trigger) else { return };
        let never = match (self.place, trigger) {
            (Place::Effect, _) => true,
            (Place::EffectModifier, _) => {
                matches!(
                    trigger,
                    Trigger::EffectApplied { .. }
                        | Trigger::EffectRemoved { .. }
                        | Trigger::CastCanceled { .. }
                        | Trigger::TargetDied { .. }
                )
            }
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

    fn ignored(&self, trigger: &Trigger, spot: &Spot, out: &mut Vec<Finding>) {
        let source = trigger.source_filter().is_some_and(|f| !f.is_any());
        let target = trigger.target_filter().is_some_and(|f| !f.is_any());
        let position = !trigger.position_constraints().is_empty();

        let mut ignore = |field: &'static str, why: &str| {
            let message = format!("ignored {}{why}", self.place);
            out.push(spot.key(field).warning("ignored-field", message));
        };
        let is_change = matches!(
            trigger,
            Trigger::EffectApplied { .. } | Trigger::EffectRemoved { .. } | Trigger::ChargesChanged { .. }
        );
        let (skips_source, skips_target, skips_position, why) = match self.place {
            Place::EffectModifier if is_change => (false, false, true, ""),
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
        if self.place != Place::EffectModifier
            && let Trigger::DamageTaken {
                damage_kind,
                attack_type,
                ..
            }
            | Trigger::DamageDealt {
                damage_kind,
                attack_type,
                ..
            } = trigger
        {
            let why = ", only effect modifiers read it";
            if damage_kind.is_some() {
                ignore("damage_kind", why);
            }
            if !attack_type.is_empty() {
                ignore("attack_type", why);
            }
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
        | Trigger::ThreatModified { abilities, .. }
        | Trigger::CastCanceled { abilities } => ("abilities", abilities.is_empty()),
        Trigger::EffectApplied { effects, .. }
        | Trigger::EffectRemoved { effects, .. }
        | Trigger::ChargesChanged { effects, .. }
        | Trigger::TargetDied { effects } => ("effects", effects.is_empty()),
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
