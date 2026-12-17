//! Window style (background, opacity, border, corners, font, text color): the global values and
//! one overlay's overrides of them.

use baras_types::frame_style::{MAX_BORDER_GLOW, MAX_BORDER_WIDTH, MAX_CORNER_RADIUS};
use baras_types::{FrameStyleOverride, OverlayType, StylePreset};
use dioxus::prelude::*;

use crate::api;
use crate::components::Slider;

use super::draft::SettingsDraft;
use super::widgets::{Check, ColorRow, FontScale, Override, PercentSlider, Row};

/// Starting color when one bar color is switched on
const DEFAULT_BAR_COLOR: [u8; 4] = [78, 136, 172, 255];

/// Global window style, on the Global tab
#[component]
pub fn FrameStyleSection(draft: SettingsDraft) -> Element {
    let current_settings = draft.current();
    let style = current_settings.frame_style;

    let mut system_fonts: Signal<Vec<String>> = use_signal(Vec::new);
    use_future(move || async move {
        system_fonts.set(api::list_system_fonts().await);
    });

    rsx! {
        div { class: "settings-section",
            h4 { "Window Style" }
            div { class: "setting-row", "data-tip": "style-presets",
                label {
                    "Preset"
                    span {
                        class: "help-icon",
                        title: "Sets the window style, text color and metric bar shape for every overlay. Default and StarParse also set metric bar colors and icons, and StarParse sets the metric row text. Overlays with their own style keep it.",
                        "?"
                    }
                }
                div { class: "style-presets",
                    for preset in StylePreset::ALL {
                        button {
                            class: "btn btn-small",
                            onclick: move |_| draft.edit(|s| preset.apply(s)),
                            "{preset.label()}"
                        }
                    }
                }
            }
            p { class: "hint", "A preset only previews until you save; Discard puts everything back." }
            if !current_settings.frame_overrides.is_empty() {
                p { class: "hint",
                    {
                        let n = current_settings.frame_overrides.len();
                        if n == 1 { "1 overlay has its own window style and will not follow a preset. ".to_string() } else { format!("{n} overlays have their own window style and will not follow a preset. ") }
                    }
                    button {
                        class: "link-btn",
                        title: "Remove every overlay's own window style so all of them follow Global again",
                        onclick: move |_| draft.edit(|s| s.frame_overrides.clear()),
                        "Clear Overrides"
                    }
                }
            }
            div { class: "setting-row",
                label {
                    "Overlay Font"
                    span { class: "settings-check-note", " applies immediately" }
                }
                select {
                    value: "{current_settings.overlay_font_family}",
                    onchange: move |e: Event<FormData>| {
                        let family = e.value();
                        let mut new_settings = draft.current();
                        new_settings.overlay_font_family = family.clone();
                        draft.update(new_settings);
                        // Applies to all overlays immediately, independent of Save
                        spawn(async move {
                            let _ = api::set_overlay_font_family(family).await;
                        });
                    },
                    for font in system_fonts().iter() {
                        // `selected` (not just the select's `value`) so the active
                        // font stays chosen even though options load asynchronously.
                        option {
                            key: "{font}",
                            value: "{font}",
                            selected: *font == current_settings.overlay_font_family,
                            "{font}"
                        }
                    }
                }
            }
            Slider {
                label: "Background Opacity",
                value: style.opacity as f64,
                min: 0.0,
                max: 255.0,
                on_change: move |v: f64| draft.edit(|s| s.frame_style.opacity = v.round() as u8),
            }
            Slider {
                label: "Content Opacity",
                value: style.content_opacity as f64,
                min: 0.0,
                max: 255.0,
                tooltip: "Opacity of bars, icons and text. Metric overlays use their own Content Opacity under Metric Overlays.",
                on_change: move |v: f64| draft.edit(|s| s.frame_style.content_opacity = v.round() as u8),
            }
            ColorRow { label: "Background Color", value: style.background_color, on_change: move |v| draft.edit(|s| s.frame_style.background_color = v) }
            ColorRow { label: "Text Color", value: style.text_color, on_change: move |v| draft.edit(|s| s.frame_style.text_color = v) }
            PercentSlider {
                label: "Font Scale",
                value: style.font_scale,
                min: 30.0,
                max: 300.0,
                step: 10.0,
                tooltip: "Text size of every overlay. Alerts and Notes have their own Font Size; Raid Frames and Enemy Frames size text to their frames.",
                on_change: move |v| draft.edit(|s| s.frame_style.font_scale = v),
            }
            details { class: "collapsible",
                summary { class: "collapsible-summary", "Customize Style" }
                Slider {
                    label: "Window Corner Radius",
                    value: style.corner_radius as f64,
                    min: 0.0,
                    max: MAX_CORNER_RADIUS as f64,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.corner_radius = v as f32),
                }
                Slider {
                    label: "Element Corner Radius",
                    value: style.element_radius as f64,
                    min: 0.0,
                    max: MAX_CORNER_RADIUS as f64,
                    suffix: "px",
                    tooltip: "Corners of timer bars, boss health and bar-mode effects. Metric bars use Bar Corner Radius under Metric Overlays.",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.element_radius = v as f32),
                }
                Slider {
                    label: "Border Width",
                    value: style.border_width as f64,
                    min: 0.0,
                    max: MAX_BORDER_WIDTH as f64,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.border_width = v as f32),
                }
                ColorRow {
                    label: "Border Color",
                    value: style.border_color,
                    disabled: style.border_width == 0.0 && style.border_glow == 0.0 && style.bar_outline == 0.0,
                    on_change: move |v| draft.edit(|s| s.frame_style.border_color = v),
                }
                Slider {
                    label: "Border Glow",
                    value: style.border_glow as f64,
                    min: 0.0,
                    max: MAX_BORDER_GLOW as f64,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.border_glow = v as f32),
                }
                Slider {
                    label: "Background Shading",
                    value: (style.background_gradient * 100.0) as f64,
                    min: 0.0,
                    max: 100.0,
                    suffix: "%",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.background_gradient = v as f32 / 100.0),
                }
                Slider {
                    label: "Bar Outline",
                    value: style.bar_outline as f64,
                    min: 0.0,
                    max: MAX_BORDER_WIDTH as f64,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.bar_outline = v as f32),
                }
                Check {
                    label: "One Bar Color",
                    checked: style.bar_color.is_some(),
                    tooltip: "Draw every bar in one color instead of its own. Overrides timer colors, class colors and each metric overlay's Bar Color.",
                    on_change: move |on: bool| draft.edit(|s| s.frame_style.bar_color = on.then_some(DEFAULT_BAR_COLOR)),
                }
                if let Some(color) = style.bar_color {
                    ColorRow { label: "Bar Color", value: color, on_change: move |v| draft.edit(|s| s.frame_style.bar_color = Some(v)) }
                }
                Check {
                    label: "Tinted Bar Track",
                    checked: style.bar_track_tint,
                    tooltip: "Draw the empty part of each bar as a dark shade of its color",
                    on_change: move |on: bool| draft.edit(|s| s.frame_style.bar_track_tint = on),
                }
                Slider {
                    label: "Bar Shine",
                    value: (style.bar_shine * 100.0) as f64,
                    min: 0.0,
                    max: 100.0,
                    suffix: "%",
                    on_change: move |v: f64| draft.edit(|s| s.frame_style.bar_shine = v as f32 / 100.0),
                }
                Check {
                    label: "Centered Titles",
                    checked: style.title_centered,
                    on_change: move |on: bool| draft.edit(|s| s.frame_style.title_centered = on),
                }
                Check {
                    label: "Title Band",
                    checked: style.title_band,
                    tooltip: "Put overlay titles on a darker strip instead of over an underline",
                    on_change: move |on: bool| draft.edit(|s| s.frame_style.title_band = on),
                }
            }
        }
    }
}

/// Edit one overlay's override, dropping the entry once nothing is overridden
fn edit_override(draft: SettingsDraft, key: &str, f: impl FnOnce(&mut FrameStyleOverride)) {
    draft.edit(|s| {
        let o = s.frame_overrides.entry(key.to_string()).or_default();
        f(o);
        if o.is_empty() {
            s.frame_overrides.remove(key);
        }
    });
}

/// An overlay's text color: the global one until changed here
#[component]
pub fn TextColorRow(
    draft: SettingsDraft,
    #[props(into)] overlay: String,
    #[props(default = "Font Color")] label: &'static str,
) -> Element {
    let s = draft.current();
    let custom = s.frame_overrides.get(&overlay).is_some_and(|o| o.text_color.is_some());
    let value = s.frame_style_for(&overlay).text_color;
    let reset_key = overlay.clone();
    rsx! {
        Override {
            custom,
            on_reset: move |_| edit_override(draft, &reset_key, |o| o.text_color = None),
            ColorRow { label, value, on_change: move |v| edit_override(draft, &overlay, |o| o.text_color = Some(v)) }
        }
    }
}

/// The style options most often set per overlay, shown at the top of every overlay
/// tab. Each follows the Global tab until changed here.
#[component]
pub fn CommonOverrideRows(draft: SettingsDraft, tab_key: Signal<String>) -> Element {
    let s = draft.current();
    let key = tab_key();
    let o = s.frame_overrides.get(&key).cloned().unwrap_or_default();
    let style = s.frame_style_for(&key);

    rsx! {
        if OverlayType::from_config_key(&key).is_some_and(|kind| kind.has_font_scale()) {
            Override {
                custom: o.font_scale.is_some(),
                on_reset: move |_| edit_override(draft, &tab_key(), |o| o.font_scale = None),
                FontScale { value: style.font_scale, on_change: move |v| edit_override(draft, &tab_key(), |o| o.font_scale = Some(v)) }
            }
        }
        Override {
            custom: o.opacity.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.opacity = None),
            Slider {
                label: "Background Opacity",
                value: style.opacity as f64,
                min: 0.0,
                max: 255.0,
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.opacity = Some(v.round() as u8)),
            }
        }
        Override {
            custom: o.content_opacity.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.content_opacity = None),
            Slider {
                label: "Content Opacity",
                value: style.content_opacity as f64,
                min: 0.0,
                max: 255.0,
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.content_opacity = Some(v.round() as u8)),
            }
        }
    }
}

/// One overlay's window style overrides, as rows of the overrides section
#[component]
pub fn FrameOverrideRows(draft: SettingsDraft, tab_key: Signal<String>) -> Element {
    let s = draft.current();
    let key = tab_key();
    let o = s.frame_overrides.get(&key).cloned().unwrap_or_default();
    let style = s.frame_style_for(&key);
    let font = s.font_family_for(&key).to_string();

    let mut system_fonts: Signal<Vec<String>> = use_signal(Vec::new);
    use_future(move || async move {
        system_fonts.set(api::list_system_fonts().await);
    });

    rsx! {
        Override {
            custom: o.background_color.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.background_color = None),
            ColorRow {
                label: "Background Color",
                value: style.background_color,
                on_change: move |v| edit_override(draft, &tab_key(), |o| o.background_color = Some(v)),
            }
        }
        Override {
            custom: o.corner_radius.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.corner_radius = None),
            Slider {
                label: "Window Corner Radius",
                value: style.corner_radius as f64,
                min: 0.0,
                max: MAX_CORNER_RADIUS as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.corner_radius = Some(v as f32)),
            }
        }
        Override {
            custom: o.element_radius.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.element_radius = None),
            Slider {
                label: "Element Corner Radius",
                value: style.element_radius as f64,
                min: 0.0,
                max: MAX_CORNER_RADIUS as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.element_radius = Some(v as f32)),
            }
        }
        Override {
            custom: o.border_width.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.border_width = None),
            Slider {
                label: "Border Width",
                value: style.border_width as f64,
                min: 0.0,
                max: MAX_BORDER_WIDTH as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.border_width = Some(v as f32)),
            }
        }
        Override {
            custom: o.border_color.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.border_color = None),
            ColorRow {
                label: "Border Color",
                value: style.border_color,
                on_change: move |v| edit_override(draft, &tab_key(), |o| o.border_color = Some(v)),
            }
        }
        Override {
            custom: o.border_glow.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.border_glow = None),
            Slider {
                label: "Border Glow",
                value: style.border_glow as f64,
                min: 0.0,
                max: MAX_BORDER_GLOW as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.border_glow = Some(v as f32)),
            }
        }
        Override {
            custom: o.background_gradient.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.background_gradient = None),
            Slider {
                label: "Background Shading",
                value: (style.background_gradient * 100.0) as f64,
                min: 0.0,
                max: 100.0,
                suffix: "%",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.background_gradient = Some(v as f32 / 100.0)),
            }
        }
        Override {
            custom: o.bar_outline.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.bar_outline = None),
            Slider {
                label: "Bar Outline",
                value: style.bar_outline as f64,
                min: 0.0,
                max: MAX_BORDER_WIDTH as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| o.bar_outline = Some(v as f32)),
            }
        }
        Override {
            custom: o.font_family.is_some(),
            on_reset: move |_| edit_override(draft, &tab_key(), |o| o.font_family = None),
            Row { label: "Font",
                select {
                    value: "{font}",
                    onchange: move |e: Event<FormData>| edit_override(draft, &tab_key(), |o| o.font_family = Some(e.value())),
                    for f in system_fonts().iter() {
                        option { key: "{f}", value: "{f}", selected: *f == font, "{f}" }
                    }
                }
            }
        }
    }
}
