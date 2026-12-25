use baras_types::{ComparisonOp, Condition, Discipline, EffectHolder, EffectSelector};
use dioxus::prelude::*;

use super::discipline_selector::DisciplineSelector;
use super::effect_kit::KitBuild;
use super::encounter_editor::selectors::EffectSelectorEditor;
use crate::components::form_fields::{CheckField, Field, PickField};

/// The talents, gear, disciplines and running effects an effect or a modifier depends on. Conditions built by hand from
/// `any_of` and the like are only mentioned, and stay as they are
#[component]
pub(super) fn NeedsFields(
    conditions: Vec<Condition>,
    kit: KitBuild,
    /// An effect has its own field for them
    #[props(default)]
    with_disciplines: bool,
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
    let on_effects: Vec<(usize, OnEffect)> = (conditions.iter().enumerate())
        .filter_map(|(i, c)| Some((i, OnEffect::read(c)?)))
        .collect();
    let has_more = complex.iter().any(|c| OnEffect::read(c).is_none());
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
        for (i, state) in on_effects {
            {
                let all = all.clone();
                rsx! {
                    OnEffectFields {
                        key: "{i}",
                        state,
                        on_change: move |new: Option<OnEffect>| {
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
                list.push(OnEffect::default().write());
                on_change.call(list);
            },
            "+ Add Effect Condition"
        }
        if has_more {
            div { class: "text-muted text-sm", "Has more conditions, set in the definition file" }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum EffectState {
    #[default]
    Active,
    Missing,
    Stacks(ComparisonOp, u32),
}

impl EffectState {
    const ALL: [Self; 3] = [Self::Active, Self::Missing, Self::Stacks(ComparisonOp::Gte, 1)];

    fn label(self) -> &'static str {
        match self {
            Self::Active => "Effect Active",
            Self::Missing => "Effect Missing",
            Self::Stacks(..) => "Effect Stacks",
        }
    }
}

/// An `effect_active`, one inside a `not`, or an `effect_stacks`: one entry in the form
#[derive(Debug, Clone, PartialEq, Default)]
struct OnEffect {
    state: EffectState,
    effects: Vec<EffectSelector>,
    on: EffectHolder,
    only_mine: bool,
}

impl OnEffect {
    fn read(condition: &Condition) -> Option<Self> {
        let (state, effects, on, only_mine) = match condition {
            Condition::EffectActive { effects, on, only_mine } => (EffectState::Active, effects, on, only_mine),
            Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            } => (EffectState::Stacks(*operator, *value), effects, on, only_mine),
            Condition::Not { condition } => match condition.as_ref() {
                Condition::EffectActive { effects, on, only_mine } => (EffectState::Missing, effects, on, only_mine),
                _ => return None,
            },
            _ => return None,
        };
        Some(Self {
            state,
            effects: effects.clone(),
            on: *on,
            only_mine: *only_mine,
        })
    }

    fn write(self) -> Condition {
        let Self {
            state,
            effects,
            on,
            only_mine,
        } = self;
        match state {
            EffectState::Active => Condition::EffectActive { effects, on, only_mine },
            EffectState::Missing => Condition::Not {
                condition: Box::new(Condition::EffectActive { effects, on, only_mine }),
            },
            EffectState::Stacks(operator, value) => Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            },
        }
    }
}

#[component]
fn OnEffectFields(
    state: OnEffect,
    /// None = removed
    on_change: EventHandler<Option<OnEffect>>,
) -> Element {
    // One copy per handler
    let with = |state: &OnEffect| {
        let state = state.clone();
        move |edit: &dyn Fn(&mut OnEffect)| {
            let mut new = state.clone();
            edit(&mut new);
            on_change.call(Some(new));
        }
    };
    let (set_state, set_effects, set_operator) = (with(&state), with(&state), with(&state));
    let (set_stacks, set_on, set_mine) = (with(&state), with(&state), with(&state));
    rsx! {
        div { class: "modifier-anyof-child",
            div { class: "modifier-entry-header",
                select {
                    class: "select-inline flex-1",
                    title: "Condition",
                    onchange: move |e| {
                        if let Some(picked) = EffectState::ALL.into_iter().find(|s| s.label() == e.value()) {
                            set_state(&|c| c.state = picked);
                        }
                    },
                    for kind in EffectState::ALL {
                        option {
                            value: "{kind.label()}",
                            selected: kind.label() == state.state.label(),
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
            EffectSelectorEditor {
                label: "Effects",
                selectors: state.effects.clone(),
                on_change: move |effects: Vec<EffectSelector>| set_effects(&|c| c.effects = effects.clone()),
            }
            if let EffectState::Stacks(operator, value) = state.state {
                Field { label: "Stacks",
                    select {
                        class: "field-short",
                        title: "Comparison",
                        onchange: move |e| {
                            let operator = ComparisonOp::from_str_or(&e.value(), operator);
                            set_operator(&|c| c.state = EffectState::Stacks(operator, value));
                        },
                        for op in ComparisonOp::all() {
                            option { value: "{op.as_str()}", selected: *op == operator, "{op.label()}" }
                        }
                    }
                    input {
                        class: "field-number",
                        r#type: "number",
                        title: "Stacks",
                        min: "0",
                        step: "1",
                        value: "{value}",
                        oninput: move |e| {
                            if let Ok(value) = e.value().parse::<u32>() {
                                set_stacks(&|c| c.state = EffectState::Stacks(operator, value));
                            }
                        },
                    }
                }
            }
            Field { label: "On",
                select {
                    onchange: move |e| {
                        if let Some(on) = EffectHolder::ALL.into_iter().find(|on| on.label() == e.value()) {
                            set_on(&|c| c.on = on);
                        }
                    },
                    for on in EffectHolder::ALL {
                        option { value: "{on.label()}", selected: on == state.on, "{on.label()}" }
                    }
                }
            }
            CheckField {
                label: "Only Mine",
                checked: state.only_mine,
                on_change: move |v| set_mine(&|c| c.only_mine = v),
            }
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
