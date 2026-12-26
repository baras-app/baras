use baras_types::TimerDisplay;
use dioxus::prelude::*;

use crate::state::{Config, use_config};

use super::super::helpers::is_linux;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{Slider, SoundPicker, ToastSeverity, use_toast};

#[component]
pub(super) fn AudioSection() -> Element {
    let config = use_config().value;
    let mut toast = use_toast();
    let enabled = use_memo(move || config.read().audio.enabled);
    let mut volume = use_signal(|| config.read().audio.volume);
    let normalize = use_memo(move || config.read().audio.normalize_loudness);
    let tts = use_memo(move || config.read().audio.tts_enabled);
    let mut rate = use_signal(|| config.read().audio.tts_rate);
    let voice = use_memo(move || config.read().audio.tts_voice.clone());
    let voices = use_resource(api::list_tts_voices);
    let block = use_memo(move || config.read().timer_display.clone());
    let tts_hint = if is_linux() {
        "Reads alerts aloud when no sound is set (needs espeak)"
    } else {
        "Reads alerts aloud when no sound is set"
    };

    rsx! {
        SettingsGroup { id: "set-audio", title: "Audio",
            SwitchRow {
                label: "Sound",
                checked: enabled(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.audio.enabled = on);
                },
                button {
                    class: "btn btn-sm",
                    disabled: !enabled(),
                    onclick: move |_| {
                        spawn(async move {
                            if let Err(err) = api::preview_sound("Alert.mp3").await {
                                toast.show(format!("Couldn't play the test sound: {err}"), ToastSeverity::Normal);
                            }
                        });
                    },
                    "Test"
                }
            }
            SettingRow { label: "Volume", dim: !enabled(),
                Slider {
                    label: "",
                    value: volume() as f64,
                    min: 0.0,
                    max: 200.0,
                    suffix: "%",
                    disabled: !enabled(),
                    on_change: move |v: f64| {
                        let val = v.round() as u8;
                        volume.set(val);
                        Config::save("settings", move |cfg| cfg.audio.volume = val);
                    },
                }
            }
            SwitchRow {
                label: "Normalize Loudness",
                hint: "Plays every sound file at a similar volume; text-to-speech is not affected",
                dim: !enabled(),
                checked: normalize(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.audio.normalize_loudness = on);
                },
            }
            SwitchRow {
                label: "Text-to-Speech",
                hint: tts_hint,
                dim: !enabled(),
                checked: tts(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.audio.tts_enabled = on);
                },
                button {
                    class: "btn btn-sm",
                    disabled: !enabled() || !tts(),
                    onclick: move |_| {
                        spawn(async move {
                            if let Err(err) = api::preview_tts().await {
                                toast.show(format!("Couldn't play text-to-speech: {err}"), ToastSeverity::Normal);
                            }
                        });
                    },
                    "Test"
                }
            }
            SettingRow { label: "Voice", dim: !enabled() || !tts(),
                select {
                    class: "input input-sm",
                    disabled: !enabled() || !tts(),
                    onchange: move |e| {
                        let id = e.value();
                        Config::save("settings", move |cfg| cfg.audio.tts_voice = id);
                    },
                    option { value: "", selected: voice().is_empty(), "System Default" }
                    for v in voices().unwrap_or_default() {
                        option { key: "{v.id}", value: "{v.id}", selected: v.id == voice(), "{v.name}" }
                    }
                }
            }
            SettingRow { label: "Speaking Speed", dim: !enabled() || !tts(),
                Slider {
                    label: "",
                    value: rate() as f64,
                    min: 50.0,
                    max: 200.0,
                    step: 5.0,
                    suffix: "%",
                    disabled: !enabled() || !tts(),
                    on_change: move |v: f64| {
                        let val = v.round() as u8;
                        rate.set(val);
                        Config::save("settings", move |cfg| cfg.audio.tts_rate = val);
                    },
                }
            }
            p { class: "hint app-settings-sub",
                "When several timers could be the boss's next ability, they are grouped into a priority block. If any timer in the block has audio on, the block plays one countdown and one sound when its turn comes, in place of each timer's own. A block where every timer has audio off stays silent."
            }
            SettingRow {
                label: "Priority Block Countdown",
                hint: "Seconds counted down before the block's turn. 0 turns it off.",
                dim: !enabled(),
                input {
                    class: "input input-sm app-settings-num",
                    r#type: "number",
                    min: "0",
                    max: "10",
                    step: "1",
                    disabled: !enabled(),
                    value: "{block().block_countdown}",
                    oninput: move |e| if let Ok(secs) = e.value().parse::<u8>() {
                        let secs = secs.min(10);
                        Config::save("settings", move |cfg| cfg.timer_display.block_countdown = secs);
                    },
                }
                span { class: "app-settings-unit", "sec" }
            }
            SettingRow { label: "Priority Block Sound", hint: "Plays when the block's turn comes", dim: !enabled(),
                SoundPicker {
                    label: "",
                    speak_name: false,
                    value: Some(block().block_sound),
                    on_change: move |file: Option<String>| {
                        let file = file.unwrap_or_else(|| TimerDisplay::default().block_sound);
                        Config::save("settings", move |cfg| cfg.timer_display.block_sound = file);
                    },
                }
            }
        }
    }
}
