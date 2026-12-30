use dioxus::prelude::*;

use crate::api;
use crate::components::Slider;
use crate::state::{Config, use_config};
use crate::types::OverlayType;

use super::draft::SettingsDraft;
use super::frame_style::FrameStyleSection;
use super::widgets::{NumberRow, Row};
use crate::components::multi_select::{Entry, MultiSelect};
use crate::overlay_catalog;

#[component]
pub fn GlobalTab(draft: SettingsDraft, on_open_overlay: EventHandler<OverlayType>) -> Element {
    let s = draft.current();
    let overridden: Vec<OverlayType> = OverlayType::all()
        .filter(|kind| s.has_overrides(kind.config_key()))
        .collect();
    let count = match overridden.len() {
        1 => "1 Overlay Has Its Own Style".to_string(),
        n => format!("{n} Overlays Have Their Own Style"),
    };

    rsx! {
        h4 { class: "overlay-options-title", "Overlay Defaults" }
        p { class: "hint", "Applies to all overlays. Override any of it on an overlay's own page." }
        if !overridden.is_empty() {
            details { class: "collapsible",
                summary { class: "collapsible-summary", "{count}" }
                p { class: "hint",
                    for (i, kind) in overridden.into_iter().enumerate() {
                        if i > 0 {
                            ", "
                        }
                        button { class: "link-btn", onclick: move |_| on_open_overlay.call(kind), "{kind.label()}" }
                    }
                }
                button {
                    class: "btn btn-small",
                    title: "Clear style overrides. Does not clear metrics styles.",
                    onclick: move |_| draft.edit(|s| s.clear_overrides()),
                    "Clear Overrides"
                }
            }
        }
        FrameStyleSection { draft }
    }
}

fn overlay_entries() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for (category, defs) in overlay_catalog::categories() {
        out.push((category.to_string(), Vec::new()));
        out.extend((defs.iter()).map(|d| (d.kind.label().to_string(), vec![d.kind.config_key().to_string()])));
    }
    out
}

#[component]
pub fn BehaviorTab() -> Element {
    // App-wide, not per profile: they persist on toggle, independent of the draft and its Save
    let Config { value: config, loaded } = use_config();
    let behavior = use_memo(move || config.read().overlay_behavior.clone());
    let show_cancelled = use_memo(move || config.read().timer_display.show_cancelled);
    // The slider keeps its own value while dragging; seeded once the config has loaded
    let mut overlay_fps = use_signal(|| config.peek().overlay_fps);
    use_effect(move || {
        if loaded() {
            overlay_fps.set(config.peek().overlay_fps);
        }
    });

    rsx! {
        div { class: "settings-section",
            h4 { "Overlay Behavior" }
            p { class: "hint", "Apply to every overlay at once. No per-overlay override." }
            Slider {
                label: "Countdown Frame Rate",
                value: overlay_fps() as f64,
                min: 5.0,
                max: 30.0,
                suffix: "FPS",
                tooltip: "The rate at which overlays are redrawn. Lower the value to reduce CPU usage.",
                on_change: move |v: f64| {
                    let fps = v as u8;
                    overlay_fps.set(fps);
                    // Persists and applies immediately, independent of Save
                    spawn(async move {
                        let _ = api::set_overlay_fps(fps).await;
                    });
                },
            }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().hide_when_not_live,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                            cfg.overlay_behavior.hide_when_not_live = enabled;
                        });
                    },
                }
                "Auto-Hide When Not Live"
            }
            p { class: "hint", "Hide every overlay while viewing a historical log or logged out." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().hide_during_conversations,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                                cfg.overlay_behavior.hide_during_conversations = enabled;
                            });
                    },
                }
                "Hide in Conversations"
            }
            p { class: "hint", "Hide every overlay during in-game conversations." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().follow_data_explorer,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                            cfg.overlay_behavior.follow_data_explorer = enabled;
                        });
                    },
                }
                "Overlays Follow Analysis"
            }
            p { class: "hint", "Overlays display the fight selected in the Analysis tab." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().hide_out_of_combat,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                            cfg.overlay_behavior.hide_out_of_combat = enabled;
                        });
                    },
                }
                "Hide Out of Combat"
            }
            p { class: "hint", "Hide overlays once combat has been over for a while, and show them again when it starts." }
            if behavior().hide_out_of_combat {
                NumberRow {
                    label: "Hide After",
                    value: behavior().hide_out_of_combat_secs as f64,
                    min: 0.0,
                    max: 600.0,
                    unit: "sec",
                    on_change: move |v: f64| {
                        Config::save("settings", move |cfg| {
                            cfg.overlay_behavior.hide_out_of_combat_secs = v as u16;
                        });
                    },
                }
                Row { label: "Keep Showing",
                    MultiSelect {
                        any_label: "None",
                        noun: "overlays",
                        entries: overlay_entries(),
                        picked: behavior().keep_out_of_combat,
                        title: "Overlays that stay up out of combat",
                        group_toggle: true,
                        on_change: move |picked: Vec<String>| {
                            Config::save("settings", move |cfg| {
                                cfg.overlay_behavior.keep_out_of_combat = picked;
                            });
                        },
                    }
                }
            }
        }

        div { class: "settings-section",
            h4 { "Icons and Timer Bars" }
            p { class: "hint", "Apply to every effect, cooldown and timer overlay." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().animations,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                                cfg.overlay_behavior.animations = enabled;
                            });
                    },
                }
                "Animations"
            }
            p { class: "hint", "A glow when a cooldown comes off cooldown." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: behavior().icon_wipe,
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                                cfg.overlay_behavior.icon_wipe = enabled;
                            });
                    },
                }
                "Icon Countdown Wipe"
            }
            p { class: "hint", "Dim icons from the top down as an effect runs out; cooldowns start dimmed and clear as they come ready." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: show_cancelled(),
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        Config::save("settings", move |cfg| {
                                cfg.timer_display.show_cancelled = enabled;
                            });
                    },
                }
                "Canceled Timer X"
            }
            p { class: "hint", "Canceled timers stay briefly, dimmed with an X." }
        }
    }
}
