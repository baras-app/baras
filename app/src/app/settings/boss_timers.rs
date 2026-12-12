//! Boss timer settings on the Settings tab: the dynamic boss timers opt-out (Boss Timers) and
//! the priority block countdown and sound (Audio).

use baras_types::TimerDisplay;
use dioxus::prelude::*;

use super::super::helpers::save_setting;
use crate::api;
use crate::components::SoundPicker;
use crate::components::form_fields::{NumberField, SubSection};

fn use_timer_display() -> Signal<TimerDisplay> {
    let mut display = use_signal(TimerDisplay::default);
    use_future(move || async move {
        if let Some(config) = api::get_config().await {
            display.set(config.timer_display);
        }
    });
    display
}

#[component]
pub(super) fn TimerDisplaySettings() -> Element {
    let mut display = use_timer_display();

    rsx! {
        div { class: "settings-section",
            h4 { "Boss Timers" }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: display().dynamic_timers,
                    onchange: move |e| {
                        let on = e.checked();
                        display.write().dynamic_timers = on;
                        display.write().smooth_model_bars = on;
                        save_setting("settings", move |cfg| {
                            cfg.timer_display.dynamic_timers = on;
                            cfg.timer_display.smooth_model_bars = on;
                        });
                    },
                }
                "Enable Dynamic Timers Beta"
            }
        }
    }
}

/// Sub-section of Audio: what a priority block plays in place of its timers' own audio
#[component]
pub(super) fn BlockAudioSettings() -> Element {
    let mut display = use_timer_display();
    let current = display();

    rsx! {
        SubSection { title: "Priority Blocks",
            p { class: "hint",
                "Timers tied for the boss's next turn are grouped into a priority block. If any timer in the block has audio on, the block plays the countdown and sound below once, in place of each timer's own. A block where every timer has audio off stays silent."
            }
            NumberField {
                label: "Block Countdown",
                help: "Seconds the block counts down before its turn. 0 turns the countdown off. Only plays when a timer in the block has audio on",
                value: current.block_countdown.to_string(),
                unit: "sec",
                min: "0",
                max: "10".to_string(),
                step: "1",
                on_input: move |v: String| if let Ok(secs) = v.parse::<u8>() {
                    let secs = secs.min(10);
                    display.write().block_countdown = secs;
                    save_setting("settings", move |cfg| cfg.timer_display.block_countdown = secs);
                },
            }
            SoundPicker {
                label: "Block Sound",
                speak_name: false,
                value: Some(current.block_sound.clone()),
                on_change: move |file: Option<String>| {
                    let file = file.unwrap_or_else(|| TimerDisplay::default().block_sound);
                    display.write().block_sound.clone_from(&file);
                    save_setting("settings", move |cfg| cfg.timer_display.block_sound = file);
                },
            }
        }
    }
}
