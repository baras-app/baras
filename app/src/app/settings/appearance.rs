//! Settings → Appearance: theme, color vision, UI scale, row density, fonts
//! and motion. Every control applies and saves as it changes.

use dioxus::prelude::*;

use baras_types::Density;

use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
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
        SettingRow { label,
            select {
                class: "input input-sm",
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
pub(super) fn AppearanceSection() -> Element {
    let theme_ctl = use_context::<ThemeCtl>();
    let display = use_context::<Display>();
    let choice = (theme_ctl.choice)();
    let vision = (theme_ctl.vision)();
    let s = display.settings.read().clone();

    let mut fonts = use_signal(Vec::<String>::new);
    use_future(move || async move {
        fonts.set(api::list_system_fonts().await);
    });

    rsx! {
        div { "data-tip": "display",
            SettingsGroup { id: "set-look", title: "Appearance",
                div { "data-tip": "theme",
                    SettingRow {
                        label: "Theme",
                        hint: "Ctrl+[ and Ctrl+] cycle themes, Ctrl+\\ toggles dark and light",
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
                            class: "input input-sm",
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
                }
                SettingRow { label: "Color Vision",
                    select {
                        class: "input input-sm",
                        onchange: move |e| theme_ctl.set_vision(theme::resolve_vision(&e.value())),
                        for (id, label) in theme::VISIONS {
                            option { key: "{id}", value: "{id}", selected: *id == vision, "{label}" }
                        }
                    }
                }
                // Steps, not a slider: zooming mid-drag would move the slider under the pointer
                SettingRow { label: "UI Scale", hint: "Zooms the whole window on top of your system scaling. Large scales need a large window.",
                    select {
                        class: "input input-sm",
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
                SettingRow { label: "Row Density",
                    div { class: "filter-pills",
                        for (label, density) in [("Compact", Density::Compact), ("Standard", Density::Standard), ("Comfortable", Density::Comfortable)] {
                            button {
                                key: "{label}",
                                class: if s.density == density { "seg active" } else { "seg" },
                                onclick: move |_| display.update(move |d| d.density = density),
                                "{label}"
                            }
                        }
                    }
                }
                FontSelect {
                    label: "Interface Font",
                    value: s.ui_font.clone(),
                    fonts: fonts(),
                    on_change: move |font: String| display.update(move |d| d.ui_font = font.clone()),
                }
                FontSelect {
                    label: "Numbers Font",
                    value: s.numbers_font.clone(),
                    fonts: fonts(),
                    on_change: move |font: String| display.update(move |d| d.numbers_font = font.clone()),
                }
                SwitchRow {
                    label: "Reduce Motion",
                    hint: "Always on when your system asks for it",
                    checked: s.reduce_motion,
                    on_change: move |on: bool| display.update(move |d| d.reduce_motion = on),
                }
            }
        }
    }
}
