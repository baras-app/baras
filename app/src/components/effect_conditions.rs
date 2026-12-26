use baras_types::{AbilitySelector, ComparisonOp, Condition, Discipline, EffectHolder, EffectSelector};
use dioxus::prelude::*;

use super::discipline_selector::DisciplineSelector;
use super::effect_kit::KitBuild;
use super::encounter_editor::selectors::{AbilitySelectorEditor, EffectSelectorEditor};
use crate::components::form_fields::{CheckField, Field, NumberField, PickField};

/// The talents, gear, disciplines and what the log says that an effect or a modifier depends on. Conditions built by hand from
/// `any_of` and the like are only mentioned, and stay as they are
#[component]
pub(super) fn NeedsFields(
    conditions: Vec<Condition>,
    kit: KitBuild,
    /// An effect has its own field for them
    #[props(default)]
    with_disciplines: bool,
    /// A modifier whose trigger lands on someone
    #[props(default)]
    with_hit_target: bool,
    on_change: EventHandler<Vec<Condition>>,
) -> Element {
    let is_pick = |c: &Condition| matches!(c, Condition::Talent { .. } | Condition::Gear { .. });
    let (picks, others): (Vec<_>, Vec<_>) = conditions.iter().cloned().partition(is_pick);
    let (disciplines, complex): (Vec<_>, Vec<_>) =
        (others.iter().cloned()).partition(|c| with_disciplines && matches!(c, Condition::Discipline { .. }));

    let mut options = kit.pick_options();
    for pick in &picks {
        if !options.iter().any(|(option, _)| option == pick) {
            options.push((pick.clone(), pick.pick_ids().into_iter().map(name_from_id).collect()));
        }
    }
    let picked: Vec<String> = (options.iter())
        .filter(|(option, _)| picks.contains(option))
        .map(|(_, name)| name.clone())
        .collect();
    let mark = (!picks.is_empty() && kit.tree.is_some()).then(|| {
        if kit.meets(&picks) {
            rsx! { span { class: "tag tag-success", "Picked" } }
        } else {
            rsx! { span { class: "tag", "Not Picked" } }
        }
    });
    let names: Vec<String> = options.iter().map(|(_, name)| name.clone()).collect();
    let shown: Vec<String> = (disciplines.iter())
        .flat_map(|c| match c {
            Condition::Discipline { disciplines } => disciplines.as_slice(),
            _ => &[],
        })
        .map(|d| d.name().to_string())
        .collect();
    let picks_and_complex: Vec<Condition> = picks.iter().chain(&complex).cloned().collect();
    let on_log: Vec<(usize, LogCondition)> = (conditions.iter().enumerate())
        .filter_map(|(i, c)| Some((i, LogCondition::read(c)?)))
        .collect();
    let has_more = complex.iter().any(|c| LogCondition::read(c).is_none());
    let (with_new, all) = (conditions.clone(), conditions.clone());

    rsx! {
        if !names.is_empty() {
            PickField {
                label: "Needs",
                help: "Only works while these are picked in My Kit",
                none_label: "Any Build",
                noun: "picks",
                options: names,
                picked,
                mark,
                on_change: move |names: Vec<String>| {
                    let new = (options.iter()).filter(|(_, name)| names.contains(name)).map(|(option, _)| option.clone());
                    on_change.call(new.chain(others.iter().cloned()).collect());
                },
            }
        }
        if with_disciplines {
            Field { label: "Disciplines", help: "Only works for these disciplines. Empty = all.",
                DisciplineSelector {
                    selected: shown,
                    on_change: move |names: Vec<String>| {
                        let disciplines: Vec<Discipline> = names.iter().filter_map(|n| Discipline::from_name(n)).collect();
                        let mut new = picks_and_complex.clone();
                        if !disciplines.is_empty() {
                            new.push(Condition::Discipline { disciplines });
                        }
                        on_change.call(new);
                    },
                }
            }
        }
        for (i, state) in on_log {
            {
                let all = all.clone();
                rsx! {
                    LogConditionFields {
                        key: "{i}",
                        state,
                        with_hit_target,
                        on_change: move |new: Option<LogCondition>| {
                            let mut list = all.clone();
                            match new {
                                Some(new) => list[i] = new.write(),
                                None => {
                                    list.remove(i);
                                }
                            }
                            on_change.call(list);
                        },
                    }
                }
            }
        }
        button {
            class: "btn-dashed text-sm",
            onclick: move |_| {
                let mut list = with_new.clone();
                list.push(LogCondition::default().write());
                on_change.call(list);
            },
            "+ Add Condition"
        }
        if has_more {
            div { class: "text-muted text-sm", "Has more conditions, set in the definition file" }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Asked {
    #[default]
    EffectActive,
    EffectMissing,
    Stacks(ComparisonOp, u32),
    AbilityUsed(f32),
    Health(ComparisonOp, f32),
    InPvp,
    InPve,
}

impl Asked {
    const ALL: [Self; 7] = [
        Self::EffectActive,
        Self::EffectMissing,
        Self::Stacks(ComparisonOp::Gte, 1),
        Self::AbilityUsed(10.0),
        Self::Health(ComparisonOp::Lte, 30.0),
        Self::InPvp,
        Self::InPve,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::EffectActive => "Effect Active",
            Self::EffectMissing => "Effect Missing",
            Self::Stacks(..) => "Effect Stacks",
            Self::AbilityUsed(_) => "Ability Used",
            Self::Health(..) => "Health",
            Self::InPvp => "In PvP",
            Self::InPve => "In PvE",
        }
    }

    fn is_about_effects(self) -> bool {
        matches!(self, Self::EffectActive | Self::EffectMissing | Self::Stacks(..))
    }
}

/// A condition on what the log says, or an `effect_active` inside a `not`: one entry in the form
#[derive(Debug, Clone, PartialEq, Default)]
struct LogCondition {
    asked: Asked,
    effects: Vec<EffectSelector>,
    abilities: Vec<AbilitySelector>,
    on: EffectHolder,
    only_mine: bool,
}

impl LogCondition {
    fn read(condition: &Condition) -> Option<Self> {
        let of_effects = |asked, effects: &[EffectSelector], on: &EffectHolder, only_mine: &bool| Self {
            asked,
            effects: effects.to_vec(),
            on: *on,
            only_mine: *only_mine,
            ..Self::default()
        };
        Some(match condition {
            Condition::EffectActive { effects, on, only_mine } => {
                of_effects(Asked::EffectActive, effects, on, only_mine)
            }
            Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            } => of_effects(Asked::Stacks(*operator, *value), effects, on, only_mine),
            Condition::AbilityUsed { abilities, within_secs } => Self {
                asked: Asked::AbilityUsed(*within_secs),
                abilities: abilities.clone(),
                ..Self::default()
            },
            Condition::Health { on, operator, percent } => Self {
                asked: Asked::Health(*operator, *percent),
                on: *on,
                ..Self::default()
            },
            Condition::Not { condition } => match condition.as_ref() {
                Condition::EffectActive { effects, on, only_mine } => {
                    of_effects(Asked::EffectMissing, effects, on, only_mine)
                }
                Condition::InPvp => Self {
                    asked: Asked::InPve,
                    ..Self::default()
                },
                _ => return None,
            },
            Condition::InPvp => Self {
                asked: Asked::InPvp,
                ..Self::default()
            },
            _ => return None,
        })
    }

    fn write(self) -> Condition {
        let Self {
            asked,
            effects,
            abilities,
            on,
            only_mine,
        } = self;
        match asked {
            Asked::EffectActive => Condition::EffectActive { effects, on, only_mine },
            Asked::EffectMissing => Condition::Not {
                condition: Box::new(Condition::EffectActive { effects, on, only_mine }),
            },
            Asked::Stacks(operator, value) => Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            },
            Asked::AbilityUsed(within_secs) => Condition::AbilityUsed { abilities, within_secs },
            Asked::Health(operator, percent) => Condition::Health { on, operator, percent },
            Asked::InPvp => Condition::InPvp,
            Asked::InPve => Condition::Not {
                condition: Box::new(Condition::InPvp),
            },
        }
    }
}

#[component]
fn LogConditionFields(
    state: LogCondition,
    with_hit_target: bool,
    /// None = removed
    on_change: EventHandler<Option<LogCondition>>,
) -> Element {
    // One copy per handler
    let with = |state: &LogCondition| {
        let state = state.clone();
        move |edit: &dyn Fn(&mut LogCondition)| {
            let mut new = state.clone();
            edit(&mut new);
            on_change.call(Some(new));
        }
    };
    let (set_asked, set_effects, set_abilities) = (with(&state), with(&state), with(&state));
    let (set_compared, set_within, set_on, set_mine) = (with(&state), with(&state), with(&state), with(&state));
    let set_compared = EventHandler::new(move |asked: Asked| set_compared(&|c| c.asked = asked));
    let holders = (EffectHolder::ALL.into_iter())
        .filter(|on| with_hit_target || *on != EffectHolder::HitTarget || *on == state.on);
    rsx! {
        div { class: "modifier-anyof-child",
            div { class: "modifier-entry-header",
                select {
                    class: "select-inline flex-1",
                    title: "Condition",
                    onchange: move |e| {
                        if let Some(picked) = Asked::ALL.into_iter().find(|s| s.label() == e.value()) {
                            set_asked(&|c| c.asked = picked);
                        }
                    },
                    for kind in Asked::ALL {
                        option {
                            value: "{kind.label()}",
                            selected: kind.label() == state.asked.label(),
                            "{kind.label()}"
                        }
                    }
                }
                button {
                    class: "btn btn-xs btn-danger",
                    title: "Remove condition",
                    onclick: move |_| on_change.call(None),
                    i { class: "fa-solid fa-xmark" }
                }
            }
            if state.asked.is_about_effects() {
                EffectSelectorEditor {
                    label: "Effects",
                    selectors: state.effects.clone(),
                    on_change: move |effects: Vec<EffectSelector>| set_effects(&|c| c.effects = effects.clone()),
                }
            }
            if let Asked::Stacks(operator, value) = state.asked {
                CompareField {
                    label: "Stacks",
                    operator,
                    value: value.to_string(),
                    on_operator: move |operator| set_compared.call(Asked::Stacks(operator, value)),
                    on_value: move |text: String| {
                        if let Ok(value) = text.parse::<u32>() {
                            set_compared.call(Asked::Stacks(operator, value));
                        }
                    },
                }
            }
            if let Asked::Health(operator, percent) = state.asked {
                CompareField {
                    label: "Health",
                    operator,
                    value: percent.to_string(),
                    unit: "%",
                    on_operator: move |operator| set_compared.call(Asked::Health(operator, percent)),
                    on_value: move |text: String| {
                        if let Some(percent) = text.parse::<f32>().ok().filter(|p| (0.0..=100.0).contains(p)) {
                            set_compared.call(Asked::Health(operator, percent));
                        }
                    },
                }
            }
            if let Asked::AbilityUsed(within_secs) = state.asked {
                AbilitySelectorEditor {
                    label: "Abilities",
                    selectors: state.abilities.clone(),
                    on_change: move |abilities: Vec<AbilitySelector>| set_abilities(&|c| c.abilities = abilities.clone()),
                }
                NumberField {
                    label: "Within",
                    value: within_secs.to_string(),
                    unit: "sec",
                    min: "0",
                    step: "0.5",
                    on_input: move |v: String| {
                        if let Some(secs) = v.parse::<f32>().ok().filter(|v| *v >= 0.0) {
                            set_within(&|c| c.asked = Asked::AbilityUsed(secs));
                        }
                    },
                }
            } else if !matches!(state.asked, Asked::InPvp | Asked::InPve) {
                Field { label: "On",
                    select {
                        onchange: move |e| {
                            if let Some(on) = EffectHolder::ALL.into_iter().find(|on| on.label() == e.value()) {
                                set_on(&|c| c.on = on);
                            }
                        },
                        for on in holders {
                            option { value: "{on.label()}", selected: on == state.on, "{on.label()}" }
                        }
                    }
                }
            }
            if state.asked.is_about_effects() {
                CheckField {
                    label: "Only Mine",
                    checked: state.only_mine,
                    on_change: move |v| set_mine(&|c| c.only_mine = v),
                }
            }
        }
    }
}

#[component]
fn CompareField(
    label: &'static str,
    operator: ComparisonOp,
    value: String,
    #[props(default)] unit: &'static str,
    on_operator: EventHandler<ComparisonOp>,
    on_value: EventHandler<String>,
) -> Element {
    rsx! {
        Field { label,
            select {
                class: "field-short",
                title: "Comparison",
                onchange: move |e| on_operator.call(ComparisonOp::from_str_or(&e.value(), operator)),
                for op in ComparisonOp::all() {
                    option { value: "{op.as_str()}", selected: *op == operator, "{op.label()}" }
                }
            }
            input {
                class: "field-number",
                r#type: "number",
                title: label,
                min: "0",
                step: "1",
                value: "{value}",
                oninput: move |e| on_value.call(e.value()),
            }
            if !unit.is_empty() { span { class: "field-unit", "{unit}" } }
        }
    }
}

/// Another discipline's pick: its tree is not loaded
fn name_from_id(id: &str) -> String {
    id.split('_')
        .map(|word| {
            let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
            first.to_uppercase() + rest
        })
        .collect::<Vec<_>>()
        .join(" ")
}
