//! Options that apply to every overlay at once: style defaults (Global) and behavior switches (Behavior).

use dioxus::prelude::*;

use crate::api;
use crate::components::{Slider, ToastSeverity, use_toast};
use crate::types::OverlayType;

use super::draft::SettingsDraft;
use super::frame_style::FrameStyleSection;
use super::metrics_global::MetricsGlobalSection;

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
        p { class: "hint", "Applies to all overlays. Override any of it on an overlay's own tab." }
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
                    title: "Remove every overlay's own style so all of them follow Global again. The Metric Overlays style below stays",
                    onclick: move |_| draft.edit(|s| s.clear_overrides()),
                    "Clear Overrides"
                }
            }
        }
        FrameStyleSection { draft }
        MetricsGlobalSection { draft }
    }
}

/// Switches that act on every overlay and save as they are changed
#[component]
pub fn BehaviorTab(draft: SettingsDraft) -> Element {
    let current_settings = draft.current();

    // Behavior flags persist on toggle, independent of the draft and its Save
    let mut hide_when_not_live = use_signal(|| false);
    let mut hide_during_conversations = use_signal(|| false);
    let mut overlay_fps = use_signal(|| 10u8);
    let mut show_cancelled = use_signal(|| true);
    use_hook(move || {
        spawn(async move {
            if let Some(cfg) = api::get_config().await {
                hide_when_not_live.set(cfg.overlay_behavior.hide_when_not_live);
                hide_during_conversations.set(cfg.overlay_behavior.hide_during_conversations);
                overlay_fps.set(cfg.overlay_fps);
                show_cancelled.set(cfg.timer_display.show_cancelled);
            }
        });
    });
    let mut animations = use_signal(|| current_settings.animations);
    let mut icon_wipe = use_signal(|| current_settings.icon_wipe);
    let mut toast = use_toast();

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
                tooltip: "How often timers, effects, raid frames, alerts, cooldowns and DoTs redraw. Higher is smoother but uses more CPU.",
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
                    checked: hide_when_not_live(),
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        hide_when_not_live.set(enabled);
                        spawn(async move {
                            if let Some(mut cfg) = api::get_config().await {
                                cfg.overlay_behavior.hide_when_not_live = enabled;
                                if let Err(err) = api::update_config(&cfg).await {
                                    toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                                } else {
                                    api::apply_not_live_auto_hide().await;
                                }
                            }
                        });
                    },
                }
                "Auto-Hide When Not Live"
            }
            p { class: "hint", "Hide every overlay while viewing a historical log or logged out." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: hide_during_conversations(),
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        hide_during_conversations.set(enabled);
                        spawn(async move {
                            if let Err(err) = api::patch_config(|cfg| {
                                cfg.overlay_behavior.hide_during_conversations = enabled;
                            }).await {
                                toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                            }
                        });
                    },
                }
                "Hide in Conversations"
            }
            p { class: "hint", "Hide every overlay during in-game conversations." }
        }

        div { class: "settings-section",
            h4 { "Icons and Timer Bars" }
            p { class: "hint", "Apply to every effect, cooldown and timer overlay." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: animations(),
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        animations.set(enabled);
                        spawn(async move {
                            if let Err(err) = api::patch_config(|cfg| {
                                cfg.overlay_settings.animations = enabled;
                            }).await {
                                toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                            }
                        });
                    },
                }
                "Animations"
            }
            p { class: "hint", "A glow when a cooldown comes off cooldown." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: icon_wipe(),
                    onchange: move |e: Event<FormData>| {
                        let enabled = e.checked();
                        icon_wipe.set(enabled);
                        spawn(async move {
                            if let Err(err) = api::patch_config(|cfg| {
                                cfg.overlay_settings.icon_wipe = enabled;
                            }).await {
                                toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                            }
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
                        show_cancelled.set(enabled);
                        spawn(async move {
                            if let Err(err) = api::patch_config(|cfg| {
                                cfg.timer_display.show_cancelled = enabled;
                            }).await {
                                toast.show(format!("Failed to save settings: {}", err), ToastSeverity::Normal);
                            }
                        });
                    },
                }
                "Canceled Timer X"
            }
            p { class: "hint", "Canceled timers stay briefly, dimmed with an X." }
        }
    }
}
