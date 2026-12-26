use baras_types::preview::{PreviewAlertTiming, PreviewAudio};
use baras_types::{AlertMoment, EffectAlert, NO_SOUND, SPEAK_TEXT};
use dioxus::prelude::*;

use super::effect_conditions::NeedsFields;
use super::effect_kit::KitBuild;
use crate::components::SoundPicker;
use crate::components::editor_common::FormCard;
use crate::components::form_fields::{Field, NumberField};
use crate::types::EffectListItem;

const TEXT_HELP: &str = "Templates: {source}, {target}, {stack}, {ability}, {effect}.";
const VOICES: [&str; 4] = ["Amy", "Jim", "Yolo", "Nerevar"];
const DEFAULT_COUNTDOWN_SECS: f32 = 3.0;

#[component]
pub(super) fn AlertsCard(mut draft: Signal<EffectListItem>, is_republic: bool, kit: KitBuild) -> Element {
    let d = draft.read().clone();
    let name = d.name_for(is_republic).to_string();
    let new_text = name.clone();
    rsx! {
        FormCard {
            icon: "fa-bell",
            title: "Sounds and Alerts",
            action: rsx! {
                button {
                    class: "btn btn-xs",
                    title: "Add alert",
                    onclick: move |_| {
                        let text = Some(new_text.clone());
                        draft.write().alerts.push(EffectAlert { text, ..Default::default() });
                    },
                    i { class: "fa-solid fa-plus" }
                    " Add"
                }
            },
            for (index, alert) in d.alerts.iter().enumerate() {
                AlertEntry {
                    key: "{index}",
                    draft,
                    index,
                    alert: alert.clone(),
                    is_muted: !d.audio.enabled,
                    is_instant: d.is_alert,
                    name: name.clone(),
                    kit: kit.clone(),
                }
            }
        }
    }
}

fn edit(mut draft: Signal<EffectListItem>, index: usize, change: impl FnOnce(&mut EffectAlert)) {
    let mut effect = draft.write();
    let Some(alert) = effect.alerts.get_mut(index) else {
        return;
    };
    change(alert);
    settle_audio(&mut effect);
}

/// On without any sound means the default one, which nobody picked here
fn settle_audio(effect: &mut EffectListItem) {
    effect.audio.enabled &= effect.alerts.iter().any(EffectAlert::is_audible);
}

/// Sounds that are switched off read as none, so a new one does not bring them back
fn edit_sound(mut draft: Signal<EffectListItem>, index: usize, change: impl FnOnce(&mut EffectAlert)) {
    if !draft.peek().audio.enabled {
        let mut effect = draft.write();
        for alert in &mut effect.alerts {
            alert.sound = None;
            alert.countdown_voice = None;
        }
        effect.audio.enabled = true;
    }
    edit(draft, index, change);
}

/// With the default sound as an entry of its own
pub(super) fn with_heard_sounds(mut effect: EffectListItem) -> EffectListItem {
    if effect.audio.enabled {
        effect.alerts = effect.audio.live_alerts(&effect.alerts, effect.is_alert);
    }
    effect
}

fn change_moment(alert: &mut EffectAlert, moment: AlertMoment) {
    alert.on = moment;
    alert.stacks = moment.counts_stacks().then(|| alert.stacks.unwrap_or(1));
    let is_countdown = moment == AlertMoment::Countdown;
    alert.secs = is_countdown.then(|| alert.secs.unwrap_or(DEFAULT_COUNTDOWN_SECS));
    alert.countdown_voice = alert.countdown_voice.take().filter(|_| is_countdown);
}

#[component]
fn AlertEntry(
    mut draft: Signal<EffectListItem>,
    index: usize,
    alert: EffectAlert,
    is_muted: bool,
    /// Fires with the trigger, whatever its moment
    is_instant: bool,
    name: String,
    kit: KitBuild,
) -> Element {
    let has_logic = use_hook(|| alert.retrigger_lockout_secs.is_some() || !alert.conditions.is_empty());
    let moment = if is_instant { AlertMoment::Start } else { alert.on };
    let placeholder = match alert.is_audible() {
        true => "(none)".to_string(),
        false => name,
    };
    let voice = alert.countdown_voice.clone().filter(|_| !is_muted).unwrap_or_default();
    let sound = match alert.sound.as_deref().filter(|_| !is_muted) {
        None => Some(NO_SOUND.to_string()),
        Some(SPEAK_TEXT) => None,
        Some(file) => Some(file.to_string()),
    };

    rsx! {
        div { class: "modifier-entry",
            div { class: "modifier-entry-header",
                div { class: "flex-1",
                    Field { label: "Alert When",
                        if is_instant {
                            "Triggered"
                        } else {
                            select {
                                onchange: move |e| {
                                    let picked = e.value().parse::<usize>().ok().and_then(|i| AlertMoment::ALL.get(i).copied());
                                    if let Some(moment) = picked {
                                        edit(draft, index, |a| change_moment(a, moment));
                                    }
                                },
                                for (i, option) in AlertMoment::ALL.into_iter().enumerate() {
                                    option { value: "{i}", selected: option == moment, {option.label()} }
                                }
                            }
                        }
                    }
                }
                button {
                    class: "btn btn-xs btn-danger",
                    title: "Remove alert",
                    onclick: move |_| {
                        let mut effect = draft.write();
                        effect.alerts.remove(index);
                        settle_audio(&mut effect);
                    },
                    i { class: "fa-solid fa-trash" }
                }
            }
            if moment.counts_stacks() {
                NumberField {
                    label: "Stacks",
                    value: alert.stacks.map(|n| n.to_string()).unwrap_or_default(),
                    min: "1",
                    step: "1",
                    on_input: move |v: String| if let Ok(n) = v.parse::<u8>() { edit(draft, index, |a| a.stacks = Some(n.max(1))) },
                }
            }
            if moment == AlertMoment::Countdown {
                NumberField {
                    label: "Time Left",
                    value: alert.secs.map(|n| n.to_string()).unwrap_or_default(),
                    unit: "sec",
                    min: "0",
                    step: "0.5",
                    on_input: move |v: String| if let Ok(n) = v.parse::<f32>() { edit(draft, index, |a| a.secs = Some(n.max(0.0))) },
                }
            }
            Field { label: "Text", help: TEXT_HELP,
                input {
                    r#type: "text",
                    placeholder: "{placeholder}",
                    value: "{alert.text.clone().unwrap_or_default()}",
                    oninput: move |e| {
                        let text = Some(e.value()).filter(|v| !v.is_empty());
                        edit(draft, index, |a| a.text = text);
                    },
                }
            }
            SoundPicker {
                value: sound,
                on_change: move |picked: Option<String>| {
                    let sound = Some(picked.unwrap_or_else(|| SPEAK_TEXT.to_string())).filter(|s| s != NO_SOUND);
                    edit_sound(draft, index, |a| a.sound = sound);
                },
            }
            if moment == AlertMoment::Countdown {
                Field { label: "Countdown Voice",
                    select {
                        onchange: move |e| {
                            let voice = Some(e.value()).filter(|v| !v.is_empty());
                            edit_sound(draft, index, |a| a.countdown_voice = voice);
                        },
                        option { value: "", selected: voice.is_empty(), "Off" }
                        for v in VOICES {
                            option { value: v, selected: v == voice, "{v}" }
                        }
                    }
                }
            }
            details { class: "collapsible kit-alert-advanced", open: has_logic,
                summary { class: "collapsible-summary", "Advanced" }
                NumberField {
                    label: "Retrigger Lockout",
                    value: alert.retrigger_lockout_secs.map(|v| v.to_string()).unwrap_or_default(),
                    unit: "sec",
                    min: "0",
                    step: "0.1",
                    placeholder: "None",
                    on_input: move |v: String| {
                        let secs = v.parse::<f32>().ok().filter(|v| *v > 0.0);
                        edit(draft, index, |a| a.retrigger_lockout_secs = secs);
                    },
                }
                NeedsFields {
                    conditions: alert.conditions.clone(),
                    kit,
                    on_change: move |conditions| edit(draft, index, |a| a.conditions = conditions),
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Preview: one text and one sound of all alerts
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn preview_text(effect: &EffectListItem, name: &str) -> (Option<String>, PreviewAlertTiming) {
    let shown = effect.alerts.iter().find_map(|a| Some((a, a.shown_text(name)?)));
    let timing = match shown {
        Some((alert, _)) if !effect.is_alert => match alert.on {
            AlertMoment::Countdown => PreviewAlertTiming::Countdown(alert.secs.unwrap_or(0.0)),
            moment if moment.is_end() => PreviewAlertTiming::Expire,
            _ => PreviewAlertTiming::Start,
        },
        _ => PreviewAlertTiming::Start,
    };
    (shown.map(|(_, text)| text.to_string()), timing)
}

pub(super) fn preview_sound(effect: &EffectListItem) -> Option<PreviewAudio> {
    if !effect.audio.enabled {
        return None;
    }
    let sound = effect.alerts.iter().find(|a| a.sound.is_some());
    let voiced = (effect.alerts.iter()).find(|a| a.on == AlertMoment::Countdown && a.countdown_voice.is_some());
    let secs = |alert: Option<&EffectAlert>| alert.and_then(|a| a.secs).unwrap_or(0.0).min(10.0) as u8;
    Some(PreviewAudio {
        file: match sound {
            Some(alert) => alert.sound.clone().filter(|s| s != SPEAK_TEXT),
            // Without any sound it speaks at the end
            None => voiced.map(|_| NO_SOUND.to_string()),
        },
        offset: secs(sound.filter(|a| a.on == AlertMoment::Countdown)),
        countdown_start: secs(voiced),
        countdown_voice: voiced.and_then(|a| a.countdown_voice.clone()),
        instant: effect.is_alert || sound.is_some_and(|a| a.on != AlertMoment::Countdown && !a.on.is_end()),
    })
}
