//! The Boss Timers section of the Settings tab: the dynamic boss timers opt-out and the priority block sound.

use baras_types::TimerDisplay;
use dioxus::prelude::*;

use super::helpers::save_setting;
use crate::api;
use crate::components::SoundPicker;

#[component]
pub(super) fn TimerDisplaySettings() -> Element {
    let mut display = use_signal(TimerDisplay::default);
    use_future(move || async move {
        if let Some(config) = api::get_config().await {
            display.set(config.timer_display);
        }
    });
    let current = display();
    let mut save = move |next: TimerDisplay| {
        display.set(next.clone());
        save_setting("settings", move |cfg| cfg.timer_display = next);
    };

    rsx! {
        div { class: "settings-section",
            h4 { "Boss Timers" }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: current.dynamic_timers,
                    onchange: move |e| save(TimerDisplay {
                        dynamic_timers: e.checked(),
                        smooth_model_bars: e.checked(),
                        ..display()
                    }),
                }
                "Enable Dynamic Timers Beta"
            }
            SoundPicker {
                label: "Priority Block Sound",
                speak_name: false,
                value: Some(current.block_sound.clone()),
                on_change: move |file: Option<String>| save(TimerDisplay {
                    block_sound: file.unwrap_or_else(|| TimerDisplay::default().block_sound),
                    ..display()
                }),
            }
            p { class: "hint",
                "Bars tied for the boss's next turn share one countdown and play this sound instead of their own."
            }
        }
    }
}
