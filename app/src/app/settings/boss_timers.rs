use baras_types::TimerDisplay;
use dioxus::prelude::*;

use crate::state::{Config, use_config};

use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::components::SoundPicker;

#[component]
pub(super) fn BossTimersSection() -> Element {
    let config = use_config().value;
    let current: TimerDisplay = use_memo(move || config.read().timer_display.clone())();

    rsx! {
        SettingsGroup { id: "set-timers", title: "Boss Timers",
            SwitchRow {
                label: "Dynamic Timers",
                hint: "Bars follow the boss's actual ability order",
                checked: current.dynamic_timers,
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| {
                        cfg.timer_display.dynamic_timers = on;
                        cfg.timer_display.smooth_model_bars = on;
                    });
                },
                span { class: "tag", "Beta" }
            }
            p { class: "hint app-settings-sub",
                "When several timers could be the boss's next ability, they are grouped into a priority block. If any timer in the block has audio on, the block plays one countdown and one sound when its turn comes, in place of each timer's own. A block where every timer has audio off stays silent."
            }
            SettingRow {
                label: "Priority Block Countdown",
                hint: "Seconds counted down before the block's turn. 0 turns it off.",
                input {
                    class: "input input-sm app-settings-num",
                    r#type: "number",
                    min: "0",
                    max: "10",
                    step: "1",
                    value: "{current.block_countdown}",
                    oninput: move |e| if let Ok(secs) = e.value().parse::<u8>() {
                        let secs = secs.min(10);
                        Config::save("settings", move |cfg| cfg.timer_display.block_countdown = secs);
                    },
                }
                span { class: "app-settings-unit", "sec" }
            }
            SettingRow { label: "Priority Block Sound", hint: "Plays when the block's turn comes",
                SoundPicker {
                    label: "",
                    speak_name: false,
                    value: Some(current.block_sound.clone()),
                    on_change: move |file: Option<String>| {
                        let file = file.unwrap_or_else(|| TimerDisplay::default().block_sound);
                        Config::save("settings", move |cfg| cfg.timer_display.block_sound = file);
                    },
                }
            }
        }
    }
}
