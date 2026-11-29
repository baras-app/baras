//! Settings → Display: theme and color vision. Every control applies and
//! saves as it changes.

use dioxus::prelude::*;

use crate::theme::{self, ThemeCtl};

#[component]
pub(super) fn DisplaySettingsSection() -> Element {
    let theme_ctl = use_context::<ThemeCtl>();
    let choice = (theme_ctl.choice)();
    let vision = (theme_ctl.vision)();

    rsx! {
        div { class: "settings-section",
            h4 { "Display" }

            // ─── Theme ─────────────────────────────────────────────────────
            div { class: "setting-row",
                label { "Theme" }
                button { class: "btn btn-sm", title: "Previous theme (Ctrl+[)", onclick: move |_| theme_ctl.step(false),
                    i { class: "fa-solid fa-chevron-left" }
                }
                select {
                    onchange: move |e| theme_ctl.set(theme::resolve(&e.value())),
                    option { value: theme::AUTO, selected: choice == theme::AUTO, "{theme::AUTO_LABEL}" }
                    for group in theme::GROUPS {
                        optgroup { key: "{group}", label: "{group}",
                            for t in theme::THEMES.iter().filter(|t| t.group == *group) {
                                option { key: "{t.id}", value: "{t.id}", selected: t.id == choice, "{t.label}" }
                            }
                        }
                    }
                }
                button { class: "btn btn-sm", title: "Next theme (Ctrl+])", onclick: move |_| theme_ctl.step(true),
                    i { class: "fa-solid fa-chevron-right" }
                }
            }
            p { class: "hint", "Ctrl+] and Ctrl+[ step through themes from any page." }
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
        }
    }
}
