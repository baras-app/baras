use dioxus::prelude::*;

use crate::components::editor_common::FormCard;
use crate::components::form_fields::{CheckField, Field, NumberField, SubSection};

use super::effect_conditions::NeedsFields;
use super::effect_kit::KitBuild;
use super::encounter_editor::selectors::{AbilitySelectorEditor, EffectSelectorEditor, EntityFilterDropdown};
use crate::types::{
    AbilitySelector, ChargeDirection, EffectModifier, EffectSelector, EntityFilter, MitigationType, Trigger,
};
use baras_types::{AttackType, DamageKind};

// ─────────────────────────────────────────────────────────────────────────────
// Modifier Trigger Type (UI discriminant)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Default)]
enum ModifierTriggerType {
    /// Changes the duration from the start
    Always,
    #[default]
    AbilityCast,
    CastCanceled,
    DamageTaken,
    DamageDealt,
    HealingTaken,
    HealingDealt,
    EffectApplied,
    EffectRemoved,
    ChargesChanged,
    SelfChargesChanged,
    ResourceSpent,
    KillingBlow,
    TargetDied,
    CombatEnd,
    AnyOf,
}

impl ModifierTriggerType {
    fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::AbilityCast => "Ability Cast",
            Self::CastCanceled => "Cast Canceled",
            Self::DamageTaken => "Damage Taken",
            Self::DamageDealt => "Damage Dealt",
            Self::HealingTaken => "Healing Taken",
            Self::HealingDealt => "Healing Dealt",
            Self::EffectApplied => "Effect Applied",
            Self::EffectRemoved => "Effect Removed",
            Self::ChargesChanged => "Charges Changed",
            Self::SelfChargesChanged => "Self Charges Changed",
            Self::ResourceSpent => "Resource Spent",
            Self::KillingBlow => "Killing Blow",
            Self::TargetDied => "Target Died",
            Self::CombatEnd => "Combat End",
            Self::AnyOf => "Any Of (OR)",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        Self::all().iter().copied().find(|t| t.label() == label)
    }

    fn all() -> &'static [Self] {
        &[
            Self::Always,
            Self::AbilityCast,
            Self::CastCanceled,
            Self::DamageTaken,
            Self::DamageDealt,
            Self::HealingTaken,
            Self::HealingDealt,
            Self::EffectApplied,
            Self::EffectRemoved,
            Self::ChargesChanged,
            Self::SelfChargesChanged,
            Self::ResourceSpent,
            Self::KillingBlow,
            Self::TargetDied,
            Self::CombatEnd,
            Self::AnyOf,
        ]
    }

    fn leaf() -> &'static [Self] {
        let all = Self::all();
        &all[1..all.len() - 1]
    }

    fn from_trigger(trigger: &Trigger) -> Self {
        match trigger {
            Trigger::AbilityCast { .. } => Self::AbilityCast,
            Trigger::DamageTaken { .. } => Self::DamageTaken,
            Trigger::DamageDealt { .. } => Self::DamageDealt,
            Trigger::HealingTaken { .. } => Self::HealingTaken,
            Trigger::HealingDealt { .. } => Self::HealingDealt,
            Trigger::EffectApplied { .. } => Self::EffectApplied,
            Trigger::EffectRemoved { .. } => Self::EffectRemoved,
            Trigger::ChargesChanged { .. } => Self::ChargesChanged,
            Trigger::SelfChargesChanged { .. } => Self::SelfChargesChanged,
            Trigger::ResourceSpent { .. } => Self::ResourceSpent,
            Trigger::KillingBlow => Self::KillingBlow,
            Trigger::CastCanceled { .. } => Self::CastCanceled,
            Trigger::TargetDied { .. } => Self::TargetDied,
            Trigger::CombatEnd => Self::CombatEnd,
            Trigger::AnyOf { .. } => Self::AnyOf,
            _ => Self::AbilityCast,
        }
    }

    fn default_trigger(self) -> Option<Trigger> {
        Some(match self {
            Self::Always => return None,
            Self::AbilityCast => Trigger::AbilityCast {
                abilities: vec![],
                source: Default::default(),
                target: Default::default(),
                position: vec![],
            },
            Self::CastCanceled => Trigger::CastCanceled { abilities: vec![] },
            Self::DamageTaken => Trigger::DamageTaken {
                abilities: vec![],
                source: Default::default(),
                target: Default::default(),
                mitigation: vec![],
                damage_kind: None,
                attack_type: vec![],
                position: vec![],
            },
            Self::DamageDealt => Trigger::DamageDealt {
                abilities: vec![],
                source: Default::default(),
                target: Default::default(),
                mitigation: vec![],
                damage_kind: None,
                attack_type: vec![],
                position: vec![],
            },
            Self::HealingTaken => Trigger::HealingTaken {
                abilities: vec![],
                source: Default::default(),
                target: Default::default(),
                position: vec![],
            },
            Self::HealingDealt => Trigger::HealingDealt {
                abilities: vec![],
                source: Default::default(),
                target: Default::default(),
                position: vec![],
            },
            Self::EffectApplied => Trigger::EffectApplied {
                effects: vec![],
                source: Default::default(),
                target: Default::default(),
                position: vec![],
            },
            Self::EffectRemoved => Trigger::EffectRemoved {
                effects: vec![],
                source: Default::default(),
                target: Default::default(),
                position: vec![],
            },
            Self::ChargesChanged => Trigger::ChargesChanged {
                effects: vec![],
                direction: None,
            },
            Self::SelfChargesChanged => Trigger::SelfChargesChanged { direction: None },
            Self::ResourceSpent => Trigger::ResourceSpent { per_amount: 0.0 },
            Self::KillingBlow => Trigger::KillingBlow,
            Self::TargetDied => Trigger::TargetDied { effects: vec![] },
            Self::CombatEnd => Trigger::CombatEnd,
            Self::AnyOf => Trigger::AnyOf { conditions: vec![] },
        })
    }
}

fn supports_crit(trigger: &Trigger) -> bool {
    match trigger {
        Trigger::DamageTaken { .. }
        | Trigger::DamageDealt { .. }
        | Trigger::HealingTaken { .. }
        | Trigger::HealingDealt { .. } => true,
        Trigger::AnyOf { conditions } => conditions.iter().any(supports_crit),
        _ => false,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Trigger type select (shared by the modifier header and AnyOf children)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Props, Clone, PartialEq)]
struct TriggerTypeSelectProps {
    current: ModifierTriggerType,
    options: &'static [ModifierTriggerType],
    /// None for `Always`
    on_change: EventHandler<Option<Trigger>>,
}

#[component]
fn TriggerTypeSelect(props: TriggerTypeSelectProps) -> Element {
    rsx! {
        select {
            class: "select-inline flex-1",
            value: "{props.current.label()}",
            onchange: move |e: Event<FormData>| {
                if let Some(t) = ModifierTriggerType::from_label(&e.value()) {
                    props.on_change.call(t.default_trigger());
                }
            },
            for tt in props.options {
                option { value: "{tt.label()}", selected: *tt == props.current, "{tt.label()}" }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Modifier List Editor
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Props, Clone, PartialEq)]
pub struct ModifierListEditorProps {
    pub modifiers: Vec<EffectModifier>,
    pub kit: KitBuild,
    pub on_change: EventHandler<Vec<EffectModifier>>,
}

#[component]
pub fn ModifierListEditor(props: ModifierListEditorProps) -> Element {
    let modifiers = props.modifiers.clone();

    rsx! {
        FormCard {
            icon: "fa-sliders",
            title: "Modifiers",
            action: rsx! {
                button {
                    class: "btn btn-xs",
                    title: "Add modifier",
                    onclick: {
                        let modifiers = modifiers.clone();
                        let on_change = props.on_change;
                        move |_| {
                            let mut mods = modifiers.clone();
                            mods.push(EffectModifier {
                                trigger: ModifierTriggerType::DamageTaken.default_trigger(),
                                adjust_duration_secs: 0.0,
                                add_charges: 0,
                                per_stack: false,
                                requires_crit: false,
                                refill_duration: false,
                                retrigger_lockout_secs: None,
                                icd_from_application: false,
                                icd_affected_by_alacrity: false,
                                max_duration_secs: None,
                                cancel: false,
                                conditions: vec![],
                            });
                            on_change.call(mods);
                        }
                    },
                    i { class: "fa-solid fa-plus" }
                    " Add"
                }
            },
            if modifiers.is_empty() {
                div { class: "text-muted text-sm py-xs",
                    "No modifiers configured. Add one to reactively adjust this effect's duration when events occur."
                }
            }
            for (idx, modifier) in modifiers.iter().enumerate() {
                {
                    let on_change = props.on_change;
                    let all_modifiers = modifiers.clone();
                    rsx! {
                        SingleModifierEditor {
                            key: "{idx}",
                            modifier: modifier.clone(),
                            kit: props.kit.clone(),
                            index: idx,
                            on_update: {
                                let all_modifiers = all_modifiers.clone();
                                move |updated: EffectModifier| {
                                    let mut mods = all_modifiers.clone();
                                    mods[idx] = updated;
                                    on_change.call(mods);
                                }
                            },
                            on_remove: {
                                let all_modifiers = all_modifiers.clone();
                                move |_| {
                                    let mut mods = all_modifiers.clone();
                                    mods.remove(idx);
                                    on_change.call(mods);
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Single Modifier Editor
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Props, Clone, PartialEq)]
struct SingleModifierEditorProps {
    modifier: EffectModifier,
    kit: KitBuild,
    index: usize,
    on_update: EventHandler<EffectModifier>,
    on_remove: EventHandler<()>,
}

#[component]
fn SingleModifierEditor(props: SingleModifierEditorProps) -> Element {
    let trigger_type =
        (props.modifier.trigger.as_ref()).map_or(ModifierTriggerType::Always, ModifierTriggerType::from_trigger);
    let modifier = props.modifier.clone();
    let on_update = props.on_update;

    rsx! {
        div { class: "modifier-entry",
            div { class: "modifier-entry-header",
                TriggerTypeSelect {
                    current: trigger_type,
                    options: ModifierTriggerType::all(),
                    on_change: {
                        let modifier = modifier.clone();
                        let on_update = props.on_update;
                        move |t: Option<Trigger>| {
                            let mut m = modifier.clone();
                            // Nothing else means anything without one
                            if t.is_none() {
                                (m.cancel, m.refill_duration, m.requires_crit) = (false, false, false);
                                (m.max_duration_secs, m.retrigger_lockout_secs) = (None, None);
                                (m.icd_from_application, m.icd_affected_by_alacrity) = (false, false);
                            }
                            set_trigger(&mut m, t);
                            on_update.call(m);
                        }
                    }
                }
                button {
                    class: "btn btn-xs btn-danger",
                    title: "Remove modifier",
                    onclick: {
                        let on_remove = props.on_remove;
                        move |_| on_remove.call(())
                    },
                    i { class: "fa-solid fa-trash" }
                }
            }

            NeedsFields {
                conditions: modifier.conditions.clone(),
                kit: props.kit.clone(),
                with_disciplines: true,
                with_hit_target: modifier.trigger.as_ref().is_some_and(Trigger::has_hit_target),
                on_change: {
                    let modifier = modifier.clone();
                    move |c| update(&modifier, on_update, |m| m.conditions = c)
                },
            }

            if let Some(trigger) = &modifier.trigger {
                SubSection { title: "Trigger",
                    {render_trigger_fields(trigger, EventHandler::new({
                        let modifier = modifier.clone();
                        move |t: Trigger| update(&modifier, on_update, |m| set_trigger(m, Some(t)))
                    }))}
                    NumberField {
                        label: "Retrigger Lockout",
                        help: "Ignores this modifier's trigger for this many seconds after it fires, even if the effect ends and starts again",
                        value: modifier.retrigger_lockout_secs.map(|v| v.to_string()).unwrap_or_default(),
                        unit: "sec",
                        min: "0",
                        step: "0.1",
                        placeholder: "None",
                        on_input: {
                            let modifier = modifier.clone();
                            move |v: String| update(&modifier, on_update, |m| m.retrigger_lockout_secs = v.parse::<f32>().ok().filter(|v| *v > 0.0))
                        },
                    }
                    if supports_crit(trigger) {
                        CheckField {
                            label: "Requires Critical Hit",
                            checked: modifier.requires_crit,
                            on_change: {
                                let modifier = modifier.clone();
                                move |v| update(&modifier, on_update, |m| m.requires_crit = v)
                            },
                        }
                    }
                    if modifier.retrigger_lockout_secs.is_some() {
                        CheckField {
                            label: "Lockout from Application",
                            help: "Starts the lockout when the effect is applied, so the modifier cannot fire right away",
                            checked: modifier.icd_from_application,
                            on_change: {
                                let modifier = modifier.clone();
                                move |v| update(&modifier, on_update, |m| m.icd_from_application = v)
                            },
                        }
                        CheckField {
                            label: "Lockout Affected by Alacrity",
                            help: "Shortens the lockout by your alacrity, like the effect's duration",
                            checked: modifier.icd_affected_by_alacrity,
                            on_change: {
                                let modifier = modifier.clone();
                                move |v| update(&modifier, on_update, |m| m.icd_affected_by_alacrity = v)
                            },
                        }
                    }
                }
            }

            SubSection { title: "Modifier",
                if modifier.trigger.is_some() {
                    CheckField {
                        label: "Cancel Effect",
                        help: "Remove the effect when this modifier fires instead of adjusting its duration",
                        checked: modifier.cancel,
                        on_change: {
                            let modifier = modifier.clone();
                            move |v| update(&modifier, on_update, |m| m.cancel = v)
                        },
                    }
                }
                if !modifier.cancel {
                    if modifier.trigger.is_some() {
                        CheckField {
                            label: "Refill Duration",
                            help: "Refill the effect to its maximum duration, including adjustment (if applicable).",
                            checked: modifier.refill_duration,
                            on_change: {
                                let modifier = modifier.clone();
                                move |v| update(&modifier, on_update, |m| m.refill_duration = v)
                            },
                        }
                    }
                    NumberField {
                        label: "Duration Adjust",
                        value: modifier.adjust_duration_secs.to_string(),
                        unit: "sec",
                        step: "0.1",
                        on_input: {
                            let modifier = modifier.clone();
                            move |v: String| update(&modifier, on_update, |m| m.adjust_duration_secs = v.parse().unwrap_or(0.0))
                        },
                    }
                    if modifier.trigger.is_none() {
                        NumberField {
                            label: "Add Charges",
                            value: modifier.add_charges.to_string(),
                            min: "0",
                            step: "1",
                            on_input: {
                                let modifier = modifier.clone();
                                move |v: String| update(&modifier, on_update, |m| m.add_charges = v.parse().unwrap_or(0))
                            },
                        }
                    }
                    if !modifier.refill_duration && modifier.trigger.as_ref().is_some_and(Trigger::has_stacks) {
                        CheckField { nested: true,
                            label: "Per Stack",
                            checked: modifier.per_stack,
                            on_change: {
                                let modifier = modifier.clone();
                                move |v| update(&modifier, on_update, |m| m.per_stack = v)
                            },
                        }
                    }
                    if modifier.trigger.is_some() {
                        NumberField {
                            label: "Max Duration",
                            help: "The maximum duration this effect can obtain through this modifier.",
                            value: modifier.max_duration_secs.map(|v| v.to_string()).unwrap_or_default(),
                            unit: "sec",
                            min: "0",
                            step: "0.5",
                            placeholder: "None",
                            on_input: {
                                let modifier = modifier.clone();
                                move |v: String| update(&modifier, on_update, |m| m.max_duration_secs = v.parse::<f32>().ok().filter(|v| *v > 0.0))
                            },
                        }
                    }
                }
            }
        }
    }
}

fn set_trigger(modifier: &mut EffectModifier, trigger: Option<Trigger>) {
    modifier.per_stack &= trigger.as_ref().is_some_and(Trigger::has_stacks);
    if trigger.is_some() {
        modifier.add_charges = 0;
    }
    modifier.trigger = trigger;
}

fn update(modifier: &EffectModifier, on_update: EventHandler<EffectModifier>, edit: impl FnOnce(&mut EffectModifier)) {
    let mut m = modifier.clone();
    edit(&mut m);
    on_update.call(m);
}

// ─────────────────────────────────────────────────────────────────────────────
// Trigger-specific field rendering
// ─────────────────────────────────────────────────────────────────────────────

fn render_trigger_fields(trigger: &Trigger, on_change: EventHandler<Trigger>) -> Element {
    match trigger {
        Trigger::AbilityCast { abilities, .. }
        | Trigger::CastCanceled { abilities }
        | Trigger::HealingTaken { abilities, .. }
        | Trigger::HealingDealt { abilities, .. } => render_abilities(trigger, abilities, on_change),
        Trigger::DamageTaken {
            abilities,
            mitigation,
            damage_kind,
            attack_type,
            ..
        }
        | Trigger::DamageDealt {
            abilities,
            mitigation,
            damage_kind,
            attack_type,
            ..
        } => {
            let picked_kind = damage_kind.map_or("Any", DamageKind::label);
            let set_kind = edits(trigger, on_change, |t, kind: Option<DamageKind>| {
                if let Trigger::DamageTaken { damage_kind, .. } | Trigger::DamageDealt { damage_kind, .. } = t {
                    *damage_kind = kind;
                }
            });
            let set_types = edits(trigger, on_change, |t, types: Vec<AttackType>| {
                if let Trigger::DamageTaken { attack_type, .. } | Trigger::DamageDealt { attack_type, .. } = t {
                    *attack_type = types;
                }
            });
            let set_mitigation = edits(trigger, on_change, |t, results: Vec<MitigationType>| {
                if let Trigger::DamageTaken { mitigation, .. } | Trigger::DamageDealt { mitigation, .. } = t {
                    *mitigation = results;
                }
            });
            rsx! {
                {render_abilities(trigger, abilities, on_change)}
                Field { label: "Damage Kind",
                    select {
                        onchange: move |e: Event<FormData>| {
                            set_kind.call(DamageKind::ALL.iter().copied().find(|kind| kind.label() == e.value()));
                        },
                        option { value: "Any", selected: damage_kind.is_none(), "Any" }
                        for kind in DamageKind::ALL {
                            option { value: "{kind.label()}", selected: kind.label() == picked_kind, "{kind.label()}" }
                        }
                    }
                }
                {render_checks("Attack Type", AttackType::ALL, AttackType::label, attack_type, set_types)}
                {render_checks("Mitigation", MitigationType::ALL, MitigationType::display_name, mitigation, set_mitigation)}
            }
        }
        Trigger::EffectApplied {
            effects,
            source,
            target,
            ..
        }
        | Trigger::EffectRemoved {
            effects,
            source,
            target,
            ..
        } => rsx! {
            {render_effects(trigger, effects, on_change)}
            Field { label: "Source",
                EntityFilterDropdown {
                    label: "",
                    value: source.clone(),
                    options: EntityFilter::source_options(),
                    on_change: edits(trigger, on_change, |t, filter: EntityFilter| {
                        if let Some(source) = t.source_filter_mut() {
                            *source = filter;
                        }
                    }),
                }
            }
            Field { label: "Target",
                EntityFilterDropdown {
                    label: "",
                    value: target.clone(),
                    options: EntityFilter::target_options(),
                    on_change: edits(trigger, on_change, |t, filter: EntityFilter| {
                        if let Some(target) = t.target_filter_mut() {
                            *target = filter;
                        }
                    }),
                }
            }
        },
        Trigger::TargetDied { effects } => render_effects(trigger, effects, on_change),
        Trigger::ChargesChanged { effects, direction } => {
            let (effs, dir) = (effects.clone(), *direction);
            rsx! {
                EffectSelectorEditor {
                    label: "Effects",
                    selectors: effs.clone(),
                    on_change: move |effects: Vec<EffectSelector>| on_change.call(Trigger::ChargesChanged { effects, direction: dir })
                }
                {render_direction_select(dir, EventHandler::new(move |direction| on_change.call(Trigger::ChargesChanged {
                    effects: effs.clone(),
                    direction,
                })))}
            }
        }
        Trigger::SelfChargesChanged { direction } => render_direction_select(
            *direction,
            EventHandler::new(move |direction| on_change.call(Trigger::SelfChargesChanged { direction })),
        ),
        Trigger::ResourceSpent { per_amount } => rsx! {
            NumberField {
                label: "Per Amount",
                help: "Scale the duration adjust by (amount spent / this value). 0 = flat adjust per spend event",
                value: per_amount.to_string(),
                min: "0",
                step: "1",
                placeholder: "0 (flat)",
                on_input: move |v: String| on_change.call(Trigger::ResourceSpent {
                    per_amount: v.parse::<f32>().unwrap_or(0.0).max(0.0),
                }),
            }
        },
        Trigger::AnyOf { conditions } => {
            let conds = conditions.clone();
            rsx! {
                div { class: "modifier-anyof",
                    for (i, child) in conds.iter().enumerate() {
                        div { class: "modifier-anyof-child", key: "{i}",
                            div { class: "modifier-entry-header",
                                TriggerTypeSelect {
                                    current: ModifierTriggerType::from_trigger(child),
                                    options: ModifierTriggerType::leaf(),
                                    on_change: {
                                        let conds = conds.clone();
                                        move |t: Option<Trigger>| {
                                            let Some(t) = t else { return };
                                            let mut c = conds.clone();
                                            c[i] = t;
                                            on_change.call(Trigger::AnyOf { conditions: c });
                                        }
                                    }
                                }
                                button {
                                    class: "btn btn-xs btn-danger",
                                    title: "Remove condition",
                                    onclick: {
                                        let conds = conds.clone();
                                        move |_| {
                                            let mut c = conds.clone();
                                            c.remove(i);
                                            on_change.call(Trigger::AnyOf { conditions: c });
                                        }
                                    },
                                    i { class: "fa-solid fa-xmark" }
                                }
                            }
                            {render_trigger_fields(child, EventHandler::new({
                                let conds = conds.clone();
                                move |t: Trigger| {
                                    let mut c = conds.clone();
                                    c[i] = t;
                                    on_change.call(Trigger::AnyOf { conditions: c });
                                }
                            }))}
                        }
                    }
                    button {
                        class: "btn-dashed text-sm",
                        onclick: {
                            let conds = conds.clone();
                            move |_| {
                                let mut c = conds.clone();
                                c.extend(ModifierTriggerType::default().default_trigger());
                                on_change.call(Trigger::AnyOf { conditions: c });
                            }
                        },
                        "+ Add Condition"
                    }
                }
            }
        }
        _ => rsx! {},
    }
}

/// Writes one field of the trigger and leaves the others
fn edits<T: 'static>(
    trigger: &Trigger,
    on_change: EventHandler<Trigger>,
    edit: fn(&mut Trigger, T),
) -> EventHandler<T> {
    let trigger = trigger.clone();
    EventHandler::new(move |value| {
        let mut new = trigger.clone();
        edit(&mut new, value);
        on_change.call(new);
    })
}

fn render_abilities(trigger: &Trigger, abilities: &[AbilitySelector], on_change: EventHandler<Trigger>) -> Element {
    rsx! {
        AbilitySelectorEditor {
            label: "Abilities",
            selectors: abilities.to_vec(),
            on_change: edits(trigger, on_change, |t, new: Vec<AbilitySelector>| {
                if let Some(abilities) = t.abilities_mut() {
                    *abilities = new;
                }
            }),
        }
    }
}

fn render_effects(trigger: &Trigger, effects: &[EffectSelector], on_change: EventHandler<Trigger>) -> Element {
    rsx! {
        EffectSelectorEditor {
            label: "Effects",
            selectors: effects.to_vec(),
            on_change: edits(trigger, on_change, |t, new: Vec<EffectSelector>| {
                if let Some(effects) = t.effects_mut() {
                    *effects = new;
                }
            }),
        }
    }
}

fn render_checks<T: Copy + PartialEq + 'static>(
    label: &'static str,
    all: &'static [T],
    name: fn(T) -> &'static str,
    picked: &[T],
    on_change: EventHandler<Vec<T>>,
) -> Element {
    let boxes = all.iter().map(|&item| {
        let picked = picked.to_vec();
        let text = name(item);
        rsx! {
            label { key: "{text}", class: "field-check",
                input {
                    r#type: "checkbox",
                    checked: picked.contains(&item),
                    onchange: move |e: Event<FormData>| {
                        let mut new = picked.clone();
                        new.retain(|x| *x != item);
                        if e.checked() {
                            new.push(item);
                        }
                        on_change.call(new);
                    }
                }
                "{text}"
            }
        }
    });
    rsx! {
        Field { label, {boxes} }
    }
}

fn render_direction_select(
    direction: Option<ChargeDirection>,
    on_change: EventHandler<Option<ChargeDirection>>,
) -> Element {
    rsx! {
        Field { label: "Direction",
            select {
                value: "{direction_label(direction)}",
                onchange: move |e: Event<FormData>| {
                    on_change.call(match e.value().as_str() {
                        "Increased" => Some(ChargeDirection::Increased),
                        "Decreased" => Some(ChargeDirection::Decreased),
                        "Neutral" => Some(ChargeDirection::Neutral),
                        _ => None,
                    });
                },
                option { value: "Any", selected: direction.is_none(), "Any" }
                option { value: "Increased", selected: direction == Some(ChargeDirection::Increased), "Increased" }
                option { value: "Decreased", selected: direction == Some(ChargeDirection::Decreased), "Decreased" }
                option { value: "Neutral", selected: direction == Some(ChargeDirection::Neutral), "Neutral" }
            }
        }
    }
}

fn direction_label(direction: Option<ChargeDirection>) -> &'static str {
    match direction {
        Some(ChargeDirection::Increased) => "Increased",
        Some(ChargeDirection::Decreased) => "Decreased",
        Some(ChargeDirection::Neutral) => "Neutral",
        None => "Any",
    }
}
