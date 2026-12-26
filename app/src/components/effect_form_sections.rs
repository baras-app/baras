use baras_types::EffectContent;
use dioxus::prelude::*;

use super::discipline_selector::DisciplineSelector;
use super::effect_conditions::PicksField;
use super::effect_editor::slug_id;
use super::effect_form_trigger::is_state;
use super::effect_kit::{KitBuild, secs_text};
use super::effect_trigger::effect_icon_id;
use crate::components::ability_icon::use_icon_url;
use crate::components::editor_common::FormCard;
use crate::components::form_fields::{
    CheckField, Field, Help, NoteField, NumberField, PickField, SubSection, TextField, TogglePill,
};
use crate::components::mirror_names::on_side;
use crate::types::{DisplayTarget, EffectListItem};
use crate::utils::{color_to_hex, parse_hex_color};

const DISPLAY_TEXT_HELP: &str = "Text shown on the overlay. Defaults to effect name. Templates: {source}, {target}, {stack}, {ability}, {effect}. Templating does not appear in previews.";

fn on_effects_overlay(targets: &[DisplayTarget]) -> bool {
    targets.iter().any(|t| {
        matches!(
            t,
            DisplayTarget::EffectsA | DisplayTarget::EffectsB | DisplayTarget::EffectsC
        )
    })
}

fn on_cooldowns(targets: &[DisplayTarget]) -> bool {
    targets
        .iter()
        .any(|t| matches!(t, DisplayTarget::Cooldowns | DisplayTarget::CooldownsB))
}

fn effect_targets() -> impl Iterator<Item = DisplayTarget> {
    DisplayTarget::all()
        .iter()
        .copied()
        .filter(|t| !matches!(t, DisplayTarget::None))
}

// ─────────────────────────────────────────────────────────────────────────────
// Basics and definition: the name and note, and what the effect is
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub(super) fn BasicsCard(mut draft: Signal<EffectListItem>, is_republic: bool) -> Element {
    let d = draft.read().clone();
    rsx! {
        FormCard { icon: "fa-tag", title: "Basics",
            TextField { label: "Name", value: d.name_for(is_republic).to_string(), on_input: move |v| draft.write().rename(v, is_republic) }
            NoteField { value: d.note.clone(), on_input: move |v| draft.write().note = v }
            Field { label: "Content",
                for content in EffectContent::ALL {
                    TogglePill {
                        label: content.label(),
                        active: d.content == content,
                        on_click: move |_| draft.write().content = content,
                    }
                }
            }
            CheckField { label: "Enabled", checked: d.enabled, on_change: move |v| draft.write().enabled = v }
        }
    }
}

/// `effect_id` is the saved id; a draft types its own
#[component]
pub(super) fn DefinitionCard(mut draft: Signal<EffectListItem>, is_draft: bool, effect_id: String) -> Element {
    let d = draft.read().clone();
    rsx! {
        FormCard { icon: "fa-fingerprint", title: "Definition",
            Field { label: "Type", help: "Tracked shows the effect on its overlays for its duration; Instant alert only fires alert text and audio on trigger",
                for (label, alert) in [("Tracked", false), ("Instant Alert", true)] {
                    TogglePill {
                        label,
                        active: d.is_alert == alert,
                        on_click: move |_| draft.write().is_alert = alert,
                    }
                }
            }
            // Drafts pick their ID (blank = made from the name); saved IDs are fixed
            if is_draft {
                Field { label: "Effect ID", help: "Unique ID, lowercase snake_case. Leave blank to make one from the name.",
                    input {
                        r#type: "text",
                        placeholder: "{slug_id(&d.name)}",
                        value: "{d.id}",
                        oninput: move |e| draft.write().id = e.value(),
                    }
                }
            } else {
                Field { label: "Effect ID",
                    code { class: "id-display", "{effect_id}" }
                }
            }
        }
    }
}

const DISCIPLINE_FILTER_HELP: &str =
    "If empty, no restriction. When set, NPCs, companions, and players whose discipline isn't known yet never match.";

/// What the player must play, and who else it is about
#[component]
pub(super) fn ActiveForCard(mut draft: Signal<EffectListItem>, kit: KitBuild) -> Element {
    let d = draft.read().clone();
    rsx! {
        FormCard { icon: "fa-user-check", title: "Active For",
            SubSection { title: "You",
                Field { label: "Disciplines", help: "Only works while you play one of these. Empty = all.",
                    DisciplineSelector {
                        selected: d.disciplines.clone(),
                        on_change: move |v: Vec<String>| draft.write().disciplines = v,
                    }
                }
                PicksField {
                    conditions: d.conditions.clone(),
                    kit,
                    on_change: move |c| draft.write().conditions = c,
                }
            }
            SubSection { title: "Source and Target", help: DISCIPLINE_FILTER_HELP,
                Field { label: "Source", help: "Restrict the source to players of these disciplines/roles.",
                    DisciplineSelector {
                        selected: d.source_disciplines.clone(),
                        include_roles: true,
                        empty_label: "Any Discipline",
                        on_change: move |v: Vec<String>| draft.write().source_disciplines = v,
                    }
                }
                Field { label: "Target", help: "Restrict the target to players of these disciplines/roles.",
                    DisciplineSelector {
                        selected: d.target_disciplines.clone(),
                        include_roles: true,
                        empty_label: "Any Discipline",
                        on_change: move |v: Vec<String>| draft.write().target_disciplines = v,
                    }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Display: everything about how it looks
// ─────────────────────────────────────────────────────────────────────────────

const COUNTDOWN_HELP: &str = "Show the remaining-time text on this effect's icon. Uncheck to hide the countdown for just this effect. The overlay's own 'Show countdown' setting must also be on.";
const ABSENT_HELP: &str = "Always show this effect's icon when playing a matching discipline: grayed out while the effect is inactive, colored while active (e.g. tank guard, sniper cover). Requires the discipline to be detected.";

#[component]
fn ShowCheck(
    label: &'static str,
    #[props(default)] help: &'static str,
    checked: bool,
    on_change: EventHandler<bool>,
) -> Element {
    rsx! {
        label { class: "field-check",
            input { r#type: "checkbox", checked, onchange: move |e| on_change.call(e.checked()) }
            "{label}"
            if !help.is_empty() { Help { text: help } }
        }
    }
}

/// An instant alert shows on no overlay: only its color and icon apply
#[component]
pub(super) fn DisplayCard(mut draft: Signal<EffectListItem>, is_republic: bool) -> Element {
    let d = draft.read().clone();
    let color_hex = color_to_hex(&d.color.unwrap_or([128, 128, 128, 255]));
    let icon = effect_icon_id(d.icon_ability_id, &d.trigger);
    let (icon_preview_url, icon_loaded) = use_icon_url(icon.map(|id| on_side(id, is_republic)));
    let targets = d.display_targets.clone();
    let on_effects = !d.is_alert && on_effects_overlay(&targets);
    let cooldown = !d.is_alert && on_cooldowns(&targets);

    rsx! {
        FormCard { icon: "fa-display", title: "Display",
            if !d.is_alert {
                PickField {
                    label: "Overlays",
                    help: "Overlays this effect will appear on. Pick several to show the same effect on more than one overlay.",
                    none_label: "No Overlay",
                    noun: "overlays",
                    options: effect_targets().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                    picked: targets.iter().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                    on_change: move |picked: Vec<String>| {
                        draft.write().display_targets =
                            effect_targets().filter(|t| picked.iter().any(|p| p == t.label())).collect();
                    },
                }
                Field { label: "Display Text", help: DISPLAY_TEXT_HELP,
                    input {
                        r#type: "text",
                        placeholder: "{d.name_for(is_republic)}",
                        value: "{d.display_text.clone().unwrap_or_default()}",
                        oninput: move |e| {
                            let v = e.value();
                            draft.write().display_text = (!v.is_empty()).then_some(v);
                        }
                    }
                }
            }
            Field { label: "Color",
                input {
                    r#type: "color",
                    value: "{color_hex}",
                    class: "color-picker",
                    oninput: move |e| {
                        if let Some(c) = parse_hex_color(&e.value()) {
                            draft.write().color = Some(c);
                        }
                    }
                }
            }
            Field { label: "Icon ID", help: "Ability ID to use for the icon. Leave blank to auto-detect from trigger.",
                if let Some(ref url) = icon_preview_url() {
                    img { src: "{url}", class: "icon-preview", width: "24", height: "24", alt: "Icon preview" }
                } else if !icon_loaded() {
                    span { class: "icon-preview pending" }
                }
                input {
                    r#type: "text",
                    placeholder: "(auto)",
                    value: "{d.icon_ability_id.map(|id| id.to_string()).unwrap_or_default()}",
                    oninput: move |e| draft.write().icon_ability_id = e.value().parse::<u64>().ok(),
                }
                if icon_loaded() && icon_preview_url().is_none() && d.icon_ability_id.is_some() {
                    span { class: "field-unit", "(not found)" }
                }
            }
            Field { label: "Show",
                ShowCheck { label: "Icon", checked: d.show_icon, on_change: move |v| draft.write().show_icon = v }
                if on_effects {
                    ShowCheck {
                        label: "Countdown",
                        help: COUNTDOWN_HELP,
                        checked: d.show_countdown,
                        on_change: move |v| draft.write().show_countdown = v,
                    }
                    ShowCheck {
                        label: "When Absent",
                        help: ABSENT_HELP,
                        checked: d.track_uptime,
                        on_change: move |v: bool| {
                            let mut d = draft.write();
                            d.track_uptime = v;
                            if !v {
                                d.track_uptime_after_first = false;
                            }
                        },
                    }
                    if d.track_uptime {
                        ShowCheck {
                            label: "Only After First Appearance",
                            help: "Hide the grayed-out icon until this effect has been applied at least once this session. After that, it persists as usual while the effect is inactive.",
                            checked: d.track_uptime_after_first,
                            on_change: move |v| draft.write().track_uptime_after_first = v,
                        }
                    }
                }
                if on_effects || cooldown {
                    ShowCheck {
                        label: "Source",
                        help: "Show who applied this effect on the overlay",
                        checked: d.display_source,
                        on_change: move |v| draft.write().display_source = v,
                    }
                    ShowCheck {
                        label: "Target",
                        help: "Show who this effect targets (hidden when the target is the source)",
                        checked: d.show_target,
                        on_change: move |v| draft.write().show_target = v,
                    }
                }
            }
            if on_effects || (!d.is_alert && targets.contains(&DisplayTarget::RaidFrames)) {
                Field { label: "Stacks",
                    ShowCheck {
                        label: "Show Count at 1",
                        help: "Always display a stack count for this effect, starting at 1. Non-stacking effects show \"1\"; real counts show as they climb. Raid frames normally hide counts below 2.",
                        checked: d.show_single_stack,
                        on_change: move |v| draft.write().show_single_stack = v,
                    }
                    if on_effects {
                        ShowCheck {
                            label: "Emphasize",
                            help: "Draw this effect's stack count large and centered with the countdown in the corner. Works even when the overlay's own 'Emphasize stacked effects' setting is off.",
                            checked: d.stack_priority,
                            on_change: move |v| draft.write().stack_priority = v,
                        }
                    }
                }
            }
            if !d.is_alert {
                NumberField {
                    label: "Show at",
                    help: "Only display the effect when this many seconds remain. 0 = always visible",
                    value: d.show_at_secs.to_string(),
                    unit: "sec remaining",
                    min: "0",
                    max: d.duration_secs.unwrap_or(999.0).to_string(),
                    on_input: move |v: String| if let Ok(v) = v.parse::<f32>() {
                        let mut d = draft.write();
                        d.show_at_secs = v.min(d.duration_secs.unwrap_or(f32::MAX)).max(0.0);
                    },
                }
            }
            if cooldown {
                NumberField {
                    label: "Ready State",
                    help: "Seconds before expiration to show the cooldown as ready",
                    value: d.cooldown_ready_secs.to_string(),
                    unit: "sec",
                    min: "0",
                    step: "0.1",
                    on_input: move |v: String| if let Ok(v) = v.parse::<f32>() { draft.write().cooldown_ready_secs = v.max(0.0) },
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Duration (tracked effects only)
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub(super) fn DurationCard(
    mut draft: Signal<EffectListItem>,
    kit: KitBuild,
    /// The player's number is final: no talent or discipline changes it
    is_own_duration: bool,
) -> Element {
    let d = draft.read().clone();
    let lengths = if is_own_duration { Vec::new() } else { kit.lengths(&d) };
    let cooldown = on_cooldowns(&d.display_targets);
    rsx! {
        FormCard { icon: "fa-clock", title: "Duration",
            NumberField {
                label: "Duration",
                help: "How long the effect displays (seconds). Set to 0 for effects that track via game events",
                value: d.duration_secs.unwrap_or(0.0).to_string(),
                unit: "sec",
                min: "0",
                on_input: move |v: String| draft.write().duration_secs = v.parse::<f32>().ok().filter(|&v| v > 0.0),
            }
            if !lengths.is_empty() {
                div { class: "kit-lengths",
                    for l in lengths {
                        div { class: if l.is_current { "active" }, span { "{l.label}" } span { class: "kit-length", {secs_text(l.secs)} } }
                    }
                }
            }
            CheckField {
                label: "Duration Affected by Alacrity",
                help: "Adjusts the effect duration based on the player's alacrity stat",
                checked: d.is_affected_by_alacrity,
                on_change: move |v| draft.write().is_affected_by_alacrity = v,
            }
            NumberField {
                label: "Max Charges",
                value: d.max_charges.map(|v| v.to_string()).unwrap_or_default(),
                min: "1",
                step: "1",
                placeholder: "1",
                on_input: move |v: String| draft.write().max_charges = v.parse::<u8>().ok().filter(|v| *v > 1),
            }
            // Cooldowns always ignore effect removed, so they don't get the choice
            if !cooldown {
                CheckField {
                    label: "Fixed Duration",
                    help: "Use the duration timer instead of tracking when the game removes the effect",
                    checked: d.ignore_effect_removed,
                    on_change: move |v| draft.write().ignore_effect_removed = v,
                }
            }
            SubSection { title: "Tracking",
                CheckField {
                    label: "Persist Past Death",
                    help: "Keep showing effect after player dies",
                    checked: d.persist_past_death,
                    on_change: move |v| draft.write().persist_past_death = v,
                }
                if !d.trigger.any_branch(&is_state) {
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
}
