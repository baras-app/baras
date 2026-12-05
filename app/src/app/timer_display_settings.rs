//! The Boss Timers section of the Settings tab: the dynamic boss timers opt-out.

use baras_types::TimerDisplay;
use dioxus::prelude::*;

use super::helpers::save_setting;
use crate::api;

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
        display.set(next);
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
                        ..current
                    }),
                }
                "Enable Dynamic boss timer beta"
            }
        }
    }
}
