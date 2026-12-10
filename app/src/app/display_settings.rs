//! Settings → Display: theme, color vision, UI scale, fonts, row density,
//! clock format and motion. Every control applies and saves as it changes.

use dioxus::prelude::*;

use baras_types::Density;

use crate::api;
use crate::components::form_fields::TogglePill;
use crate::display::Display;
use crate::theme::{self, ThemeCtl};

// Zoom multiplies the system's display scaling, so small steps suit a high
// system scale; large ones need a big window (175% of 1280×650 lays the page
// out below the 960×600 minimum in docs/ui-sizing.md)
const UI_SCALES: [u16; 9] = [75, 80, 90, 100, 110, 125, 135, 150, 175];

/// "Default" (the built-in stack) followed by the installed fonts
#[component]
fn FontSelect(label: &'static str, value: String, fonts: Vec<String>, on_change: EventHandler<String>) -> Element {
    rsx! {
        div { class: "setting-row",
            label { "{label}" }
            select {
                onchange: move |e| on_change.call(e.value()),
                option { value: "", selected: value.is_empty(), "Default" }
                for font in fonts {
                    // `selected` per option: the list arrives after the first render
                    option { key: "{font}", value: "{font}", selected: font == value, "{font}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn DisplaySettingsSection() -> Element {
    let theme_ctl = use_context::<ThemeCtl>();
    let display = use_context::<Display>();
    let choice = (theme_ctl.choice)();
    let vision = (theme_ctl.vision)();
    let s = display.settings.read().clone();
    let crate::tips::TipCtl { mut tip, mut sticky } = use_context();

    let mut fonts = use_signal(Vec::<String>::new);
    use_future(move || async move {
        fonts.set(api::list_system_fonts().await);
    });

    rsx! {
        div { class: "settings-section",
            h4 { "Display" }

            // ─── Theme ─────────────────────────────────────────────────────
            div { class: "setting-row", "data-tip": "theme",
                label { "Theme" }
                div { class: "filter-pills", title: "Switch between dark and light themes (Ctrl+\\)",
                    for (scheme, light) in theme::SCHEMES {
                        button {
                            key: "{scheme}",
                            class: "seg",
                            class: if theme_ctl.is_light() == *light { "active" },
                            onclick: move |_| theme_ctl.set_scheme(*light),
                            "{scheme}"
                        }
                    }
                }
                button { class: "btn btn-sm", title: "Previous theme (Ctrl+[)", onclick: move |_| theme_ctl.step(false),
                    i { class: "fa-solid fa-chevron-left" }
                }
                select {
                    onchange: move |e| theme_ctl.set(theme::resolve(&e.value())),
                    option { value: theme::AUTO, selected: choice == theme::AUTO, "{theme::AUTO_LABEL}" }
                    for (scheme, light) in theme::SCHEMES {
                        for group in theme::GROUPS {
                            if theme::THEMES.iter().any(|t| t.group == *group && t.light == *light) {
                                optgroup { key: "{scheme}-{group}", label: "{scheme} · {group}",
                                    for t in theme::THEMES.iter().filter(|t| t.group == *group && t.light == *light) {
                                        option { key: "{t.id}", value: "{t.id}", selected: t.id == choice, "{t.label}" }
                                    }
                                }
                            }
                        }
                    }
                }
                button { class: "btn btn-sm", title: "Next theme (Ctrl+])", onclick: move |_| theme_ctl.step(true),
                    i { class: "fa-solid fa-chevron-right" }
                }
            }
            p { class: "hint", "Ctrl+] and Ctrl+[ step through the dark or light themes from any page; Ctrl+\\ switches between dark and light." }
            div { class: "setting-row",
                label { "Color vision" }
                select {
                    onchange: move |e| theme_ctl.set_vision(theme::resolve_vision(&e.value())),
                    for (id, label) in theme::VISIONS {
                        option { key: "{id}", value: "{id}", selected: *id == vision, "{label}" }
                    }
                }
            }
            p { class: "hint", "Recolors damage, healing and other metric and status colors to stay distinct. Works with any theme." }

            // ─── Size and text ─────────────────────────────────────────────
            // Steps, not a slider: zooming mid-drag would move the slider under the pointer
            div { class: "setting-row",
                label { title: "Zooms the whole window, like browser zoom, on top of your system scaling. Large scales need a large window.", "UI scale" }
                select {
                    onchange: move |e| {
                        if let Ok(pct) = e.value().parse::<u16>() {
                            display.update(move |d| d.ui_scale = pct);
                        }
                    },
                    for pct in UI_SCALES {
                        option { key: "{pct}", value: "{pct}", selected: pct == s.ui_scale, "{pct}%" }
                    }
                }
            }
            FontSelect {
                label: "Interface font",
                value: s.ui_font.clone(),
                fonts: fonts(),
                on_change: move |font: String| display.update(move |d| d.ui_font = font.clone()),
            }
            FontSelect {
                label: "Numbers font",
                value: s.numbers_font.clone(),
                fonts: fonts(),
                on_change: move |font: String| display.update(move |d| d.numbers_font = font.clone()),
            }
            div { class: "setting-row",
                label { "Row density" }
                for (label, density) in [("Compact", Density::Compact), ("Standard", Density::Standard), ("Comfortable", Density::Comfortable)] {
                    TogglePill {
                        label,
                        active: s.density == density,
                        on_click: move |_| display.update(move |d| d.density = density),
                    }
                }
            }

            // ─── Time and motion ───────────────────────────────────────────
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: s.clock_12h,
                    onchange: move |e| {
                        let on = e.checked();
                        display.update(move |d| d.clock_12h = on);
                    },
                }
                "12-hour clock"
            }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: s.reduce_motion,
                    onchange: move |e| {
                        let on = e.checked();
                        display.update(move |d| d.reduce_motion = on);
                    },
                }
                "Reduce motion"
            }
            p { class: "hint", "Turns off animations and transitions. Always on when your system asks for reduced motion." }
            label { class: "settings-check",
                input {
                    r#type: "checkbox",
                    checked: s.show_tips,
                    onchange: move |e| {
                        let on = e.checked();
                        display.update(move |d| d.show_tips = on);
                    },
                }
                "Tip of the day"
            }
            p { class: "hint", "A short tip about a BARAS feature, once a day when the app starts." }
            if cfg!(debug_assertions) {
                label { class: "settings-check",
                    input {
                        r#type: "checkbox",
                        checked: sticky(),
                        onchange: move |e| {
                            let on = e.checked();
                            sticky.set(on);
                            if on && tip.peek().is_none() {
                                tip.set(Some(&crate::tips::TIPS[0]));
                            }
                        },
                    }
                    "Sticky tips (dev build)"
                }
                p { class: "hint", "Keeps the tip card open to page through every tip; Don't show again saves nothing. Turning it on reopens the card." }
            }
        }
    }
}
