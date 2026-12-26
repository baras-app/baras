use baras_types::{AbilitySelector, ComparisonOp, Condition, Discipline, EffectHolder, EffectSelector};
use dioxus::prelude::*;

use super::discipline_selector::DisciplineSelector;
use super::effect_kit::KitBuild;
use super::encounter_editor::selectors::{AbilitySelectorEditor, EffectSelectorEditor};
use crate::components::editor_common::FormCard;
use crate::components::form_fields::{Field, NumberField, PickField, TogglePill};
use crate::types::{EffectListItem, Trigger};

fn is_pick(condition: &Condition) -> bool {
    matches!(condition, Condition::Talent { .. } | Condition::Gear { .. })
}

/// An effect's own; its disciplines, talents and gear are under Active For
#[component]
pub(super) fn ConditionsCard(mut draft: Signal<EffectListItem>, kit: KitBuild) -> Element {
    let title = {
        let d = draft.read();
        match d.trigger.any_branch(&|t| matches!(t, Trigger::While)) {
            true if d.is_alert || d.duration_secs.is_some() => "Starts When",
            true => "Shown While",
            false => "Only Starts If",
        }
    };
    rsx! {
        FormCard { icon: "fa-list-check", title,
            LogConditions {
                conditions: draft.read().conditions.clone(),
                kit,
                on_change: move |c| draft.write().conditions = c,
            }
        }
    }
}

/// Everything an alert or a modifier depends on
#[component]
pub(super) fn NeedsFields(
    conditions: Vec<Condition>,
    kit: KitBuild,
    /// A modifier whose trigger lands on someone
    #[props(default)]
    with_hit_target: bool,
    /// A modifier asks about whoever cast the effect
    #[props(default)]
    of_caster: bool,
    on_change: EventHandler<Vec<Condition>>,
) -> Element {
    let is_discipline = |c: &Condition| matches!(c, Condition::Discipline { .. });
    let (disciplines, others): (Vec<_>, Vec<_>) = conditions.iter().cloned().partition(is_discipline);
    let shown: Vec<String> = (disciplines.iter())
        .flat_map(|c| match c {
            Condition::Discipline { disciplines } => disciplines.as_slice(),
            _ => &[],
        })
        .map(|d| d.name().to_string())
        .collect();
    let disciplines_help = match of_caster {
        true => "Only works while the caster plays one of these. Empty = all.",
        false => "Only works while you play one of these. Empty = all.",
    };
    rsx! {
        Field {
            label: "Disciplines",
            help: disciplines_help,
            DisciplineSelector {
                selected: shown,
                on_change: move |names: Vec<String>| {
                    let disciplines: Vec<Discipline> = names.iter().filter_map(|n| Discipline::from_name(n)).collect();
                    let mut new = others.clone();
                    if !disciplines.is_empty() {
                        new.push(Condition::Discipline { disciplines });
                    }
                    on_change.call(new);
                },
            }
        }
        PicksField { conditions: conditions.clone(), kit: kit.clone(), on_change }
        LogConditions { conditions, kit, with_disciplines: true, with_hit_target, of_caster, on_change }
    }
}

/// Known for the local player only
#[component]
pub(super) fn PicksField(
    conditions: Vec<Condition>,
    kit: KitBuild,
    on_change: EventHandler<Vec<Condition>>,
) -> Element {
    let (picks, others): (Vec<_>, Vec<_>) = conditions.into_iter().partition(is_pick);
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
    rsx! {
        if !names.is_empty() {
            PickField {
                label: "Talents & Gear",
                help: "Only works while all of these are picked in Class Kits",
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
    }
}

/// All of the entries, or any of them. Deeper nested ones are only mentioned, and stay as they are
#[component]
fn LogConditions(
    conditions: Vec<Condition>,
    kit: KitBuild,
    /// They have a field of their own
    #[props(default)]
    with_disciplines: bool,
    #[props(default)] with_hit_target: bool,
    #[props(default)] of_caster: bool,
    on_change: EventHandler<Vec<Condition>>,
) -> Element {
    let has_field = move |c: &Condition| is_pick(c) || with_disciplines && matches!(c, Condition::Discipline { .. });
    let is_entry = move |c: &Condition| !has_field(c) && LogCondition::read(c).is_some();
    // With "any" the entries are inside this one, instead of in the list itself
    let any_at = (conditions.iter()).position(|c| {
        matches!(c, Condition::AnyOf { conditions } if conditions.len() > 1
            && conditions.iter().all(|c| LogCondition::read(c).is_some()))
    });
    let any_at = any_at.filter(|_| !conditions.iter().any(is_entry));
    let list = match any_at.map(|at| &conditions[at]) {
        Some(Condition::AnyOf { conditions }) => conditions.clone(),
        _ => conditions.clone(),
    };
    let entries: Vec<(usize, LogCondition)> = (list.iter().enumerate())
        .filter(|(_, c)| any_at.is_some() || is_entry(c))
        .filter_map(|(i, c)| Some((i, LogCondition::read(c)?)))
        .collect();
    let has_more = (conditions.iter().enumerate()).any(|(i, c)| Some(i) != any_at && !has_field(c) && !is_entry(c));

    let save = {
        let conditions = conditions.clone();
        EventHandler::new(move |list: Vec<Condition>| {
            let Some(at) = any_at else {
                on_change.call(list);
                return;
            };
            let mut new = conditions.clone();
            if list.len() > 1 {
                new[at] = Condition::AnyOf { conditions: list };
            } else {
                new.splice(at..=at, list);
            }
            on_change.call(new);
        })
    };
    let set_any = {
        let list = list.clone();
        EventHandler::new(move |is_any: bool| {
            if is_any == any_at.is_some() {
                return;
            }
            let mut new = conditions.clone();
            if let Some(at) = any_at {
                new.splice(at..=at, list.clone());
            } else {
                let (entries, others) = new.into_iter().partition(is_entry);
                new = others;
                new.push(Condition::AnyOf { conditions: entries });
            }
            on_change.call(new);
        })
    };
    let next_label = if any_at.is_some() { "Or" } else { "And" };

    rsx! {
        if entries.len() > 1 {
            Field { label: "Must Be True",
                for (label, is_any) in [("All", false), ("Any", true)] {
                    TogglePill {
                        label,
                        active: any_at.is_some() == is_any,
                        on_click: move |_| set_any.call(is_any),
                    }
                }
            }
        }
        for (nth, (i, state)) in entries.into_iter().enumerate() {
            {
                let list = list.clone();
                rsx! {
                    LogConditionFields {
                        key: "{i}",
                        label: if nth == 0 { "If" } else { next_label },
                        state,
                        kit: kit.clone(),
                        is_any: any_at.is_some(),
                        with_hit_target,
                        of_caster,
                        on_change: move |new: Option<LogCondition>| {
                            let mut list = list.clone();
                            match new {
                                Some(new) => list[i] = new.write(),
                                None => {
                                    list.remove(i);
                                }
                            }
                            save.call(list);
                        },
                    }
                }
            }
        }
        div { class: "flex",
            button {
                class: "btn-dashed text-sm",
                onclick: move |_| {
                    let mut list = list.clone();
                    list.push(LogCondition::default().write());
                    save.call(list);
                },
                "+ Add Condition"
            }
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
    AbilityNotUsed(f32),
    Health(ComparisonOp, f32),
    Picked,
    NotPicked,
    Discipline,
}

impl Asked {
    const ALL: [Self; 9] = [
        Self::EffectActive,
        Self::EffectMissing,
        Self::Stacks(ComparisonOp::Gte, 1),
        Self::AbilityUsed(10.0),
        Self::AbilityNotUsed(10.0),
        Self::Health(ComparisonOp::Lte, 30.0),
        Self::Picked,
        Self::NotPicked,
        Self::Discipline,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::EffectActive => "Effect Active",
            Self::EffectMissing => "Effect Missing",
            Self::Stacks(..) => "Effect Stacks",
            Self::AbilityUsed(_) => "Ability Used",
            Self::AbilityNotUsed(_) => "Ability Not Used",
            Self::Health(..) => "Health",
            Self::Picked => "Talent / Gear Picked",
            Self::NotPicked => "Talent / Gear Not Picked",
            Self::Discipline => "Discipline",
        }
    }

    /// Outside of "any" these have fields of their own
    fn is_only_in_any(self) -> bool {
        matches!(self, Self::Picked | Self::Discipline)
    }

    fn has_holder(self) -> bool {
        self.is_about_effects() || matches!(self, Self::Health(..))
    }

    fn is_about_effects(self) -> bool {
        matches!(self, Self::EffectActive | Self::EffectMissing | Self::Stacks(..))
    }
}

/// One entry in the form: a condition without others inside, or the opposite of one
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct LogCondition {
    asked: Asked,
    effects: Vec<EffectSelector>,
    abilities: Vec<AbilitySelector>,
    on: EffectHolder,
    only_mine: bool,
    /// A `talent` or `gear`
    pick: Option<Condition>,
    disciplines: Vec<Discipline>,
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
            Condition::Talent { .. } | Condition::Gear { .. } => Self {
                asked: Asked::Picked,
                pick: Some(condition.clone()),
                ..Self::default()
            },
            Condition::Discipline { disciplines } => Self {
                asked: Asked::Discipline,
                disciplines: disciplines.clone(),
                ..Self::default()
            },
            Condition::Not { condition } => match condition.as_ref() {
                pick @ (Condition::Talent { .. } | Condition::Gear { .. }) => Self {
                    asked: Asked::NotPicked,
                    pick: Some(pick.clone()),
                    ..Self::default()
                },
                Condition::EffectActive { effects, on, only_mine } => {
                    of_effects(Asked::EffectMissing, effects, on, only_mine)
                }
                Condition::AbilityUsed { abilities, within_secs } => Self {
                    asked: Asked::AbilityNotUsed(*within_secs),
                    abilities: abilities.clone(),
                    ..Self::default()
                },
                _ => return None,
            },
            _ => return None,
        })
    }

    pub(super) fn write(self) -> Condition {
        let Self {
            asked,
            effects,
            abilities,
            on,
            only_mine,
            pick,
            disciplines,
        } = self;
        let pick = pick.unwrap_or(Condition::Talent { id: String::new() });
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
            Asked::AbilityNotUsed(within_secs) => Condition::Not {
                condition: Box::new(Condition::AbilityUsed { abilities, within_secs }),
            },
            Asked::Health(operator, percent) => Condition::Health { on, operator, percent },
            Asked::Picked => pick,
            Asked::NotPicked => Condition::Not {
                condition: Box::new(pick),
            },
            Asked::Discipline => Condition::Discipline { disciplines },
        }
    }
}

fn holder_label(on: EffectHolder, of_caster: bool) -> &'static str {
    match on {
        EffectHolder::Player if of_caster => "Caster",
        EffectHolder::Target if of_caster => "Caster's Target",
        _ => on.label(),
    }
}

#[component]
fn LogConditionFields(
    label: &'static str,
    state: LogCondition,
    kit: KitBuild,
    is_any: bool,
    with_hit_target: bool,
    of_caster: bool,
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
    let (set_pick, set_disciplines) = (with(&state), with(&state));
    let (set_compared, set_within, set_on) = (with(&state), with(&state), with(&state));
    let set_compared = EventHandler::new(move |asked: Asked| set_compared(&|c| c.asked = asked));
    let kinds = (Asked::ALL.into_iter()).filter(|k| is_any || !k.is_only_in_any() || k.label() == state.asked.label());
    let mut picks = kit.pick_options();
    if let Some(pick) = &state.pick
        && !picks.iter().any(|(option, _)| option == pick)
    {
        let name = pick.pick_ids().into_iter().map(name_from_id).collect();
        picks.push((pick.clone(), name));
    }
    let picked = picks.iter().position(|(option, _)| state.pick.as_ref() == Some(option));
    let pick_names: Vec<String> = picks.iter().map(|(_, name)| name.clone()).collect();
    let holders = (EffectHolder::ALL.into_iter())
        .filter(|on| with_hit_target || *on != EffectHolder::HitTarget || *on == state.on);
    rsx! {
        Field { label,
                select {
                    title: "Condition",
                    onchange: move |e| {
                        if let Some(picked) = Asked::ALL.into_iter().find(|s| s.label() == e.value()) {
                            set_asked(&|c| c.asked = picked);
                        }
                    },
                    for kind in kinds {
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
        div { class: "trigger-details",
            if state.asked.is_about_effects() {
                EffectSelectorEditor {
                    label: match state.asked {
                        Asked::EffectActive => "Any Of",
                        Asked::EffectMissing => "None Of",
                        _ => "Effects",
                    },
                    selectors: state.effects.clone(),
                    with_names: true,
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
            if let Asked::AbilityUsed(within_secs) | Asked::AbilityNotUsed(within_secs) = state.asked {
                AbilitySelectorEditor {
                    label: match state.asked {
                        Asked::AbilityUsed(_) => "Any Of",
                        _ => "None Of",
                    },
                    selectors: state.abilities.clone(),
                    with_names: true,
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
                            set_within(&|c| {
                                c.asked = match c.asked {
                                    Asked::AbilityNotUsed(_) => Asked::AbilityNotUsed(secs),
                                    _ => Asked::AbilityUsed(secs),
                                }
                            });
                        }
                    },
                }
            }
            if matches!(state.asked, Asked::Picked | Asked::NotPicked) {
                Field { label: "Talent / Gear",
                    select {
                        onchange: move |e| {
                            let pick = e.value().parse::<usize>().ok().and_then(|i| picks.get(i));
                            if let Some((pick, _)) = pick {
                                set_pick(&|c| c.pick = Some(pick.clone()));
                            }
                        },
                        if picked.is_none() {
                            option { value: "", selected: true, "(select)" }
                        }
                        for (i, name) in pick_names.into_iter().enumerate() {
                            option { value: "{i}", selected: Some(i) == picked, "{name}" }
                        }
                    }
                }
            }
            if state.asked == Asked::Discipline {
                Field { label: "Any Of",
                    DisciplineSelector {
                        selected: state.disciplines.iter().map(|d| d.name().to_string()).collect::<Vec<_>>(),
                        on_change: move |names: Vec<String>| {
                            let new: Vec<Discipline> = names.iter().filter_map(|n| Discipline::from_name(n)).collect();
                            set_disciplines(&|c| c.disciplines = new.clone());
                        },
                    }
                }
            }
            if state.asked.has_holder() {
                Field { label: "On",
                    select {
                        onchange: move |e| {
                            if let Some(on) = EffectHolder::ALL.into_iter().find(|on| holder_label(*on, of_caster) == e.value()) {
                                set_on(&|c| c.on = on);
                            }
                        },
                        for on in holders {
                            option {
                                value: holder_label(on, of_caster),
                                selected: on == state.on,
                                {holder_label(on, of_caster)}
                            }
                        }
                    }
                }
            }
            if state.asked.is_about_effects() {
                Field { label: "Applied By",
                    for (label, only_mine) in [("Anyone", false), (holder_label(EffectHolder::Player, of_caster), true)] {
                        TogglePill {
                            label,
                            active: state.only_mine == only_mine,
                            on_click: {
                                let set_mine = with(&state);
                                move |_| set_mine(&|c| c.only_mine = only_mine)
                            },
                        }
                    }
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
