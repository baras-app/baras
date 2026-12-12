//! Settings → Audio: sound on/off, volume and text-to-speech, each with a test.

use dioxus::prelude::*;

use super::super::helpers::{is_linux, save_setting};
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{Slider, ToastSeverity, use_toast};
use crate::types::AppConfig;

#[component]
pub(super) fn AudioSection(config: Signal<AppConfig>) -> Element {
    let mut toast = use_toast();
    let mut enabled = use_signal(|| config.read().audio.enabled);
    let mut volume = use_signal(|| config.read().audio.volume);
    let mut tts = use_signal(|| config.read().audio.tts_enabled);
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
                    enabled.set(on);
                    save_setting("settings", move |cfg| cfg.audio.enabled = on);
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
                        save_setting("settings", move |cfg| cfg.audio.volume = val);
                    },
                }
            }
            SwitchRow {
                label: "Text-to-Speech",
                hint: tts_hint,
                dim: !enabled(),
                checked: tts(),
                on_change: move |on: bool| {
                    tts.set(on);
                    save_setting("settings", move |cfg| cfg.audio.tts_enabled = on);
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
        }
    }
}
