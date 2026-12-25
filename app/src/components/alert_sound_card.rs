use dioxus::prelude::*;

use crate::components::SoundPicker;
use crate::components::editor_common::FormCard;
use crate::components::form_fields::{CheckField, Field, NumberField, SubSection, TextField};
use crate::types::{AlertTrigger, AudioConfig};

/// The alert and sound fields effects and timers share
#[derive(Clone, PartialEq)]
pub struct AlertSound {
    pub is_alert: bool,
    pub alert_text: Option<String>,
    pub alert_on: AlertTrigger,
    pub alert_countdown_secs: Option<f32>,
    pub audio: AudioConfig,
}

/// Marker after a field's label, from the field names it covers (a timer's preference marker)
pub type MarkFn = Callback<&'static [&'static str], Option<Element>>;

type Edit = Box<dyn Fn(&mut AlertSound)>;

/// Each edit writes the whole value back
fn use_edit(value: &AlertSound, on_change: EventHandler<AlertSound>) -> Callback<Edit> {
    let value = value.clone();
    use_callback(move |f: Edit| {
        let mut next = value.clone();
        f(&mut next);
        on_change.call(next);
    })
}

/// `noun` is "Effect" or "Timer"
#[component]
pub fn AlertSoundCard(
    value: AlertSound,
    on_change: EventHandler<AlertSound>,
    noun: &'static str,
    text_help: &'static str,
    text_placeholder: &'static str,
    #[props(default)] marks: Option<MarkFn>,
) -> Element {
    rsx! {
        FormCard { icon: "fa-bell", title: "Alert & Sound",
            AlertFields { value: value.clone(), on_change, noun, text_help, text_placeholder, marks }
            SubSection { title: "Sound",
                SoundFields { value, on_change, marks }
            }
        }
    }
}

#[component]
pub fn AlertFields(
    value: AlertSound,
    on_change: EventHandler<AlertSound>,
    noun: &'static str,
    text_help: &'static str,
    text_placeholder: &'static str,
    #[props(default)] marks: Option<MarkFn>,
) -> Element {
    let mark = move |fields: &'static [&'static str]| marks.and_then(|m| m.call(fields));
    let label = move |t: AlertTrigger| match t {
        AlertTrigger::None => "None".to_string(),
        AlertTrigger::OnApply => format!("{noun} Start"),
        AlertTrigger::OnExpire => format!("{noun} End"),
        AlertTrigger::Countdown => "Countdown".to_string(),
    };
    let edit = use_edit(&value, on_change);
    let v = value;

    rsx! {
        TextField {
            label: "Alert Text",
            help: text_help,
            value: v.alert_text.clone().unwrap_or_default(),
            placeholder: text_placeholder,
            mark: mark(&["alert_text"]),
            on_input: move |s: String| edit(Box::new(move |a: &mut AlertSound| a.alert_text = (!s.is_empty()).then(|| s.clone()))),
        }
        if v.is_alert {
            Field { label: "Alert On", help: "Instant alerts always fire when triggered",
                span { class: "field-unit", "On Trigger (Instant)" }
            }
        } else {
            Field { label: "Alert On", help: "When to show the alert text: when it starts, when it ends, or never", mark: mark(&["alert_on"]),
                select {
                    onchange: move |e| {
                        let Some(&t) = e.value().parse::<usize>().ok().and_then(|i| AlertTrigger::all().get(i)) else { return };
                        edit(Box::new(move |a: &mut AlertSound| {
                            a.alert_on = t;
                            if t == AlertTrigger::Countdown && a.alert_countdown_secs.is_none() {
                                a.alert_countdown_secs = Some(3.0);
                            }
                        }));
                    },
                    for (i, t) in AlertTrigger::all().iter().enumerate() {
                        option { value: "{i}", selected: *t == v.alert_on, "{label(*t)}" }
                    }
                }
            }
            if v.alert_on == AlertTrigger::Countdown {
                NumberField {
                    label: "Countdown Window",
                    mark: mark(&["alert_countdown_secs"]),
                    help: "Show a live-updating alert during the last N seconds before it expires (0-10). Alert text shows remaining time to one decimal.",
                    value: v.alert_countdown_secs.unwrap_or(3.0).to_string(),
                    unit: "sec",
                    min: "0",
                    max: "10",
                    step: "0.5",
                    on_input: move |s: String| if let Ok(n) = s.parse::<f32>() {
                        edit(Box::new(move |a: &mut AlertSound| a.alert_countdown_secs = Some(n.clamp(0.0, 10.0))));
                    },
                }
            }
        }
    }
}

#[component]
pub fn SoundFields(
    value: AlertSound,
    on_change: EventHandler<AlertSound>,
    #[props(default)] marks: Option<MarkFn>,
) -> Element {
    let mark = move |fields: &'static [&'static str]| marks.and_then(|m| m.call(fields));
    let edit = use_edit(&value, on_change);
    let v = value;

    rsx! {
        CheckField { label: "Play a Sound", checked: v.audio.enabled, on_change: move |on| edit(Box::new(move |a: &mut AlertSound| a.audio.enabled = on)) }
        if v.audio.enabled {
            SoundPicker {
                value: v.audio.file.clone(),
                on_change: move |f: Option<String>| edit(Box::new(move |a: &mut AlertSound| a.audio.file = f.clone())),
                mark: mark(&["audio_file"]),
            }
            if !v.is_alert {
                Field { label: "Audio Offset", help: "When to play the sound relative to expiration", mark: mark(&["audio_offset"]),
                    select {
                        value: "{v.audio.offset}",
                        onchange: move |e| if let Ok(n) = e.value().parse::<u8>() { edit(Box::new(move |a: &mut AlertSound| a.audio.offset = n)) },
                        option { value: "0", "On Expiration" }
                        for s in 1..=10u8 { option { value: "{s}", "{s}s before" } }
                    }
                }
                Field { label: "Countdown", help: "Voice countdown starting at the specified seconds remaining", mark: mark(&["countdown_start", "countdown_voice"]),
                    select {
                        class: "field-short",
                        value: "{v.audio.countdown_start}",
                        onchange: move |e| if let Ok(n) = e.value().parse::<u8>() { edit(Box::new(move |a: &mut AlertSound| a.audio.countdown_start = n)) },
                        option { value: "0", "Off" }
                        for s in 1..=10u8 { option { value: "{s}", "{s}s" } }
                    }
                    select {
                        value: "{v.audio.countdown_voice.clone().unwrap_or_else(|| \"Amy\".to_string())}",
                        onchange: move |e| {
                            let voice = e.value();
                            edit(Box::new(move |a: &mut AlertSound| a.audio.countdown_voice = (voice != "Amy").then(|| voice.clone())));
                        },
                        for voice in ["Amy", "Jim", "Yolo", "Nerevar"] { option { value: voice, "{voice}" } }
                    }
                }
            }
        }
    }
}
