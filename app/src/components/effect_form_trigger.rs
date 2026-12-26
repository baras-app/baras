use baras_types::EffectHolder;
use dioxus::prelude::*;

use super::effect_conditions::LogCondition;
use super::effect_trigger::{RefreshAbilitiesEditor, TriggerAbilitiesEditor, trigger_filters};
use super::encounter_editor::selectors::{EffectSelectorEditor, EntityFilterDropdown};
use super::modifier_editor::{edits, render_direction_select};
use crate::components::editor_common::FormCard;
use crate::components::form_fields::{CheckField, Field, NumberField, SubSection, TogglePill};
use crate::types::{ChargeDirection, EffectListItem, EntityFilter, RefreshAbility, RefreshScope, Trigger};

const REFRESH_HELP: &str = "Abilities that refresh this effect's duration. Per ability: 'Min Stacks' only refreshes when the effect has at least that many stacks. Trigger 'On Cast' refreshes the moment the ability is used; 'On Heal' waits for a cast-time heal to land; 'On Damage' refreshes on any damage dealt by the ability. For 'On Cast', the 'Refresh on' control chooses Cast vs First Damage timing: 'Default' defers DoT-tracker effects to the ability's first damaging hit and refreshes everything else immediately.";

/// A trigger on health lands on nobody
const HEALTH_OF: [EffectHolder; 2] = [EffectHolder::Player, EffectHolder::Target];

#[derive(Clone, Copy, PartialEq)]
enum TriggerKind {
    EffectApplied,
    EffectRemoved,
    AbilityCast,
    DamageTaken,
    DamageDealt,
    HealingTaken,
    HealingDealt,
    ChargesChanged,
    HealthBelow,
    While,
}

impl TriggerKind {
    const ALL: [Self; 10] = [
        Self::EffectApplied,
        Self::EffectRemoved,
        Self::ChargesChanged,
        Self::AbilityCast,
        Self::DamageTaken,
        Self::DamageDealt,
        Self::HealingTaken,
        Self::HealingDealt,
        Self::HealthBelow,
        Self::While,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::EffectApplied => "Effect Applied",
            Self::EffectRemoved => "Effect Removed",
            Self::AbilityCast => "Ability Cast",
            Self::DamageTaken => "Damage Taken",
            Self::DamageDealt => "Damage Dealt",
            Self::HealingTaken => "Healing Taken",
            Self::HealingDealt => "Healing Dealt",
            Self::ChargesChanged => "Charges Changed",
            Self::HealthBelow => "Health Below",
            Self::While => "Conditions Met",
        }
    }

    fn of(trigger: &Trigger) -> Self {
        match trigger {
            Trigger::EffectRemoved { .. } => Self::EffectRemoved,
            Trigger::AbilityCast { .. } => Self::AbilityCast,
            Trigger::DamageTaken { .. } => Self::DamageTaken,
            Trigger::DamageDealt { .. } => Self::DamageDealt,
            Trigger::HealingTaken { .. } => Self::HealingTaken,
            Trigger::HealingDealt { .. } => Self::HealingDealt,
            Trigger::ChargesChanged { .. } => Self::ChargesChanged,
            Trigger::HealthBelow { .. } => Self::HealthBelow,
            Trigger::While => Self::While,
            _ => Self::EffectApplied,
        }
    }

    fn is_effect(self) -> bool {
        matches!(self, Self::EffectApplied | Self::EffectRemoved | Self::ChargesChanged)
    }

    /// Source and target carry over, and so do the effects or abilities when the new kind takes the same list
    fn convert(self, old: &Trigger) -> Trigger {
        let (source, target) = trigger_filters(old);
        let effects = old.effects().to_vec();
        let abilities = old.abilities().to_vec();
        let position = vec![];
        match self {
            Self::While => Trigger::While,
            Self::HealthBelow => Trigger::HealthBelow {
                on: EffectHolder::Player,
                percent: 30.0,
            },
            Self::ChargesChanged => Trigger::ChargesChanged {
                effects,
                direction: Some(ChargeDirection::Increased),
                source,
                target,
            },
            Self::EffectApplied => Trigger::EffectApplied {
                effects,
                source,
                target,
                position,
            },
            Self::EffectRemoved => Trigger::EffectRemoved {
                effects,
                source,
                target,
                position,
            },
            Self::AbilityCast => Trigger::AbilityCast {
                abilities,
                source,
                target,
                position,
            },
            Self::DamageTaken => Trigger::DamageTaken {
                abilities,
                source,
                target,
                mitigation: vec![],
                damage_kind: None,
                attack_type: vec![],
                position,
            },
            Self::DamageDealt => Trigger::DamageDealt {
                abilities,
                source,
                target,
                mitigation: vec![],
                damage_kind: None,
                attack_type: vec![],
                position,
            },
            Self::HealingTaken => Trigger::HealingTaken {
                abilities,
                source,
                target,
                position,
            },
            Self::HealingDealt => Trigger::HealingDealt {
                abilities,
                source,
                target,
                position,
            },
        }
    }
}

fn refresh_scope_label(scope: RefreshScope) -> &'static str {
    match scope {
        RefreshScope::Both => "Both",
        RefreshScope::Source => "Source",
        RefreshScope::Target => "Target",
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Trigger
// ─────────────────────────────────────────────────────────────────────────────

#[component]
fn TriggerFields(
    trigger: Trigger,
    on_change: EventHandler<Trigger>,
    /// One of several
    #[props(default)]
    on_remove: Option<EventHandler<()>>,
) -> Element {
    let kind = TriggerKind::of(&trigger);
    let (source, target) = trigger_filters(&trigger);
    let direction = match &trigger {
        Trigger::ChargesChanged { direction, .. } => Some(*direction),
        _ => None,
    };
    let old = trigger.clone();

    rsx! {
        Field { label: "When", help: "What starts this effect: a game buff / debuff being applied or removed or changing stacks, an ability being cast, damage / healing taken or dealt by an ability, health falling below a value, or everything under Conditions being true",
            select {
                onchange: move |e| {
                    let Some(new_kind) = TriggerKind::ALL.into_iter().find(|k| k.label() == e.value()) else { return };
                    on_change.call(new_kind.convert(&old));
                },
                for k in TriggerKind::ALL {
                    option { value: "{k.label()}", selected: k == kind, "{k.label()}" }
                }
            }
            if let Some(on_remove) = on_remove {
                button {
                    class: "btn btn-xs btn-danger",
                    title: "Remove trigger",
                    onclick: move |_| on_remove.call(()),
                    i { class: "fa-solid fa-xmark" }
                }
            }
        }
        if let Trigger::HealthBelow { on, percent } = trigger {
            div { class: "trigger-details",
                Field { label: "On",
                    select {
                        onchange: move |e| {
                            if let Some(on) = HEALTH_OF.into_iter().find(|on| on.label() == e.value()) {
                                on_change.call(Trigger::HealthBelow { on, percent });
                            }
                        },
                        for option in HEALTH_OF {
                            option { value: "{option.label()}", selected: option == on, "{option.label()}" }
                        }
                    }
                }
                NumberField {
                    label: "Health",
                    value: percent.to_string(),
                    unit: "%",
                    min: "0",
                    max: "100",
                    step: "1",
                    on_input: move |v: String| {
                        if let Some(percent) = v.parse::<f32>().ok().filter(|p| (0.0..=100.0).contains(p)) {
                            on_change.call(Trigger::HealthBelow { on, percent });
                        }
                    },
                }
            }
        } else if kind != TriggerKind::While {
        div { class: "trigger-details",
            if kind.is_effect() {
                EffectSelectorEditor {
                    label: "Effects",
                    selectors: trigger.effects().to_vec(),
                    on_change: edits(&trigger, on_change, |t, selectors| {
                        if let Some(e) = t.effects_mut() { *e = selectors }
                    }),
                }
            } else {
                Field { label: "Abilities", top: true,
                    TriggerAbilitiesEditor {
                        abilities: trigger.abilities().to_vec(),
                        on_change: edits(&trigger, on_change, |t, abilities| {
                            if let Some(a) = t.abilities_mut() { *a = abilities }
                        }),
                    }
                }
            }
            if let Some(direction) = direction {
                {render_direction_select(direction, edits(&trigger, on_change, |t, new| {
                    if let Trigger::ChargesChanged { direction, .. } = t { *direction = new }
                }))}
            }
            Field { label: "Source", help: "Who must cast/apply for this effect to trigger (e.g., Local Player = you, Any = anyone)",
                EntityFilterDropdown {
                    label: "",
                    value: source,
                    options: EntityFilter::source_options(),
                    on_change: edits(&trigger, on_change, |t, f| {
                        if let Some(s) = t.source_filter_mut() { *s = f }
                    }),
                }
            }
            Field { label: "Target", help: "Who must receive this effect for it to trigger (e.g., Any = track on anyone, Local Player = only on you)",
                EntityFilterDropdown {
                    label: "",
                    value: target,
                    options: EntityFilter::target_options(),
                    on_change: edits(&trigger, on_change, |t, f| {
                        if let Some(target) = t.target_filter_mut() { *target = f }
                    }),
                }
            }
        }
        }
    }
}

pub(super) fn is_state(trigger: &Trigger) -> bool {
    matches!(trigger, Trigger::HealthBelow { .. } | Trigger::While)
}

const LASTS_HELP: &str = "While True shows it until that stops being true; Set Time starts it once each time it becomes true and runs its length";

/// One on a state starts out limited to combat and lasting as long as it, and `while` with a condition to fill in
fn set_trigger(mut draft: Signal<EffectListItem>, new: Trigger) {
    let mut draft = draft.write();
    if new.any_branch(&is_state) && !draft.trigger.any_branch(&is_state) {
        draft.track_outside_combat = false;
        draft.duration_secs = None;
    }
    if new.any_branch(&|t| matches!(t, Trigger::While)) && draft.conditions.is_empty() {
        draft.conditions.push(LogCondition::default().write());
    }
    draft.trigger = new;
}

#[component]
pub(super) fn TriggerCard(mut draft: Signal<EffectListItem>) -> Element {
    let d = draft.read().clone();
    let is_any_of = matches!(d.trigger, Trigger::AnyOf { .. });
    let branches: Vec<Trigger> = d.trigger.branches().into_iter().cloned().collect();
    let set = move |mut branches: Vec<Trigger>| {
        let new = match branches.len() {
            1 => branches.remove(0),
            _ => Trigger::AnyOf { conditions: branches },
        };
        set_trigger(draft, new);
    };
    let change = {
        let branches = branches.clone();
        move |i: usize, new: Option<Trigger>| {
            let mut branches = branches.clone();
            match new {
                Some(new) => branches[i] = new,
                None => {
                    branches.remove(i);
                }
            }
            set(branches);
        }
    };

    rsx! {
        FormCard { icon: "fa-bolt", title: "Trigger",
            if is_any_of {
                div { class: "modifier-anyof",
                    for (i, trigger) in branches.iter().cloned().enumerate() {
                        div { key: "{i}", class: "modifier-anyof-child",
                            TriggerFields {
                                trigger,
                                on_change: {
                                    let change = change.clone();
                                    move |new| change(i, Some(new))
                                },
                                on_remove: {
                                    let change = change.clone();
                                    move |_| change(i, None)
                                },
                            }
                        }
                    }
                }
            } else {
                TriggerFields { trigger: d.trigger.clone(), on_change: move |new| set_trigger(draft, new) }
            }
            if !d.is_alert && d.trigger.any_branch(&is_state) {
                Field { label: "Lasts", help: LASTS_HELP,
                    for (label, secs) in [("While True", None), ("Set Time", Some(d.duration_secs.unwrap_or(5.0)))] {
                        TogglePill {
                            label,
                            active: d.duration_secs.is_some() == secs.is_some(),
                            on_click: move |_| draft.write().duration_secs = secs,
                        }
                    }
                    if let Some(secs) = d.duration_secs {
                        input {
                            class: "field-number",
                            r#type: "number",
                            title: "Duration",
                            min: "0",
                            value: "{secs}",
                            oninput: move |e| {
                                if let Some(secs) = e.value().parse::<f32>().ok().filter(|secs| *secs > 0.0) {
                                    draft.write().duration_secs = Some(secs);
                                }
                            },
                        }
                        span { class: "field-unit", "sec" }
                    }
                }
            }
            div { class: "flex mb-sm",
            button {
                class: "btn-dashed text-sm",
                onclick: move |_| {
                    let mut branches = branches.clone();
                    // Most often the same people doing something else
                    let (source, target) = trigger_filters(&d.trigger);
                    branches.push(Trigger::AbilityCast { abilities: vec![], source, target, position: vec![] });
                                        set(branches);
                },
                "+ Or Another Trigger"
            }
            }

            NumberField {
                label: "Retrigger Lockout",
                help: "Ignores this effect's own trigger for this many seconds after it fires. 0 = off",
                value: d.retrigger_lockout_secs.unwrap_or(0.0).to_string(),
                unit: "sec",
                min: "0",
                on_input: move |v: String| draft.write().retrigger_lockout_secs = v.parse::<f32>().ok().filter(|&v| v > 0.0),
            }
            // Others only end with combat, see their duration
            if d.trigger.any_branch(&is_state) {
                CheckField {
                    label: "Track Outside Combat",
                    help: "Continue tracking this effect between combat encounters",
                    checked: d.track_outside_combat,
                    on_change: move |v| draft.write().track_outside_combat = v,
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Refresh (tracked effects only)
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub(super) fn RefreshCard(mut draft: Signal<EffectListItem>) -> Element {
    let d = draft.read().clone();
    rsx! {
        FormCard { icon: "fa-rotate", title: "Refresh",
            SubSection { title: "Refreshed by", help: REFRESH_HELP,
                RefreshAbilitiesEditor {
                    abilities: d.refresh_abilities.clone(),
                    on_change: move |abilities: Vec<RefreshAbility>| draft.write().refresh_abilities = abilities,
                }
            }
            Field {
                label: "Refresh Scope",
                help: "Which (source, target) axis identifies the same effect for refresh / Ignore Refreshes. Both = per (source, target) (default). Source = collapse across targets (e.g. one HealingTaken timer regardless of who was healed). Target = collapse across sources (e.g. one debuff entry regardless of which player applied it).",
                for scope in RefreshScope::all().iter().copied() {
                    TogglePill {
                        label: refresh_scope_label(scope),
                        active: scope == d.refresh_scope,
                        on_click: move |_| draft.write().refresh_scope = scope,
                    }
                }
            }
            SubSection { title: "Rules",
                CheckField {
                    label: "AoE Refresh",
                    help: "Use damage correlation to detect multi-target refreshes instead of requiring individual ApplyEffect signals per target",
                    checked: d.is_aoe_refresh,
                    on_change: move |v: bool| {
                        let mut d = draft.write();
                        d.is_aoe_refresh = v;
                        if !v {
                            d.aoe_refresh_immediate = false;
                        }
                    },
                }
                if d.is_aoe_refresh {
                    CheckField { nested: true,
                        label: "Immediate",
                        help: "Off: only refreshes targets hit at the same time as the primary target (use for DOTs like Corrosive Grenade where ongoing ticks would cause false refreshes). On: any damage hit from the ability refreshes that target.",
                        checked: d.aoe_refresh_immediate,
                        on_change: move |v| draft.write().aoe_refresh_immediate = v,
                    }
                }
                CheckField {
                    label: "Refresh Duration When Charges Modified",
                    help: "Reset timer when effect stacks change",
                    checked: d.is_refreshed_on_modify,
                    on_change: move |v| draft.write().is_refreshed_on_modify = v,
                }
                CheckField {
                    label: "Ignore Refreshes",
                    help: "When the effect is already active, do not reset its duration if the trigger fires again.",
                    checked: d.ignore_refreshes,
                    on_change: move |v| draft.write().ignore_refreshes = v,
                }
            }
        }
    }
}
