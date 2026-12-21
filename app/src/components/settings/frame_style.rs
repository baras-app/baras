//! Window style (background, opacity, border, corners, font, text color): the global values and
//! one overlay's overrides of them.

use baras_types::frame_style::{MAX_BAR_GRADIENT, MAX_BORDER_GLOW, MAX_BORDER_WIDTH, MAX_CORNER_RADIUS};
use baras_types::{
    BarTrack, FrameStyleOverride, MAX_LIST_SCALE, METRIC_STYLE_KEY, MIN_LIST_SCALE, StylePreset, uses_metric_layer,
};
use dioxus::prelude::*;

use crate::api;
use crate::components::Slider;

use super::ALL_METRICS_KEY;
use super::draft::SettingsDraft;
use super::widgets::{
    Check, ColorRow, FontScale, Override, OwnRow, PercentSlider, Row, SelectRow, StyleNav, alpha_byte, alpha_share,
};
use crate::types::{OverlaySettings, OverlayType};

/// Starting color when one bar color is switched on
const DEFAULT_BAR_COLOR: [u8; 4] = [78, 136, 172, 255];

/// Global window style, on All Overlays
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
            h4 {
                i { class: "fa-solid fa-globe" }
                " Global Overlay Style"
            }
            div { class: "setting-row", "data-tip": "style-presets",
                label {
                    "Preset"
                    span {
                        class: "help-icon",
                        title: "Restyles every overlay; overlays with their own style keep theirs.",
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
            GlobalRow { owners: owners(&current_settings, |o| o.font_family.is_some()),
                div { class: "setting-row",
                    label { "Overlay Font" }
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
            }
            GlobalRow { owners: owners(&current_settings, |o| o.opacity.is_some()),
                PercentSlider {
                    label: "Background Opacity",
                    value: alpha_share(style.opacity),
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                    on_change: move |v| draft.edit(|s| s.frame_style.opacity = alpha_byte(v)),
                }
            }
            GlobalRow { owners: owners(&current_settings, |o| o.content_opacity.is_some()),
                PercentSlider {
                    label: "Content Opacity",
                    value: alpha_share(style.content_opacity),
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                    tooltip: "How solid the bars and icons are. Text stays solid.",
                    on_change: move |v| draft.edit(|s| s.frame_style.content_opacity = alpha_byte(v)),
                }
            }
            GlobalRow { owners: owners(&current_settings, |o| o.background_color.is_some()),
                ColorRow { label: "Background Color", value: style.background_color, on_change: move |v| draft.edit(|s| s.frame_style.background_color = v) }
            }
            GlobalRow { owners: owners(&current_settings, |o| o.text_color.is_some()),
                ColorRow { label: "Font Color", value: style.text_color, on_change: move |v| draft.edit(|s| s.frame_style.text_color = v) }
            }
            GlobalRow { owners: owners(&current_settings, |o| o.font_scale.is_some()),
                PercentSlider {
                    label: "Font Scale",
                    value: style.font_scale,
                    min: 30.0,
                    max: 300.0,
                    step: 10.0,
                    tooltip: "Text size of every overlay except Alerts, Notes, Raid Frames and Enemy Frames.",
                    on_change: move |v| draft.edit(|s| s.frame_style.font_scale = v),
                }
            }
            details { class: "collapsible",
                summary { class: "collapsible-summary", "Customize Style" }
                GlobalRow { owners: owners(&current_settings, |o| o.corner_radius.is_some()),
                    Slider {
                        label: "Window Corner Radius",
                        value: style.corner_radius as f64,
                        min: 0.0,
                        max: MAX_CORNER_RADIUS as f64,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.corner_radius = v as f32),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.border_width.is_some()),
                    Slider {
                        label: "Border Width",
                        value: style.border_width as f64,
                        min: 0.0,
                        max: MAX_BORDER_WIDTH as f64,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.border_width = v as f32),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.border_color.is_some()),
                    ColorRow {
                        label: "Border Color",
                        value: style.border_color,
                        disabled: style.border_width == 0.0 && style.border_glow == 0.0,
                        on_change: move |v| draft.edit(|s| s.frame_style.border_color = v),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.border_glow.is_some()),
                    Slider {
                        label: "Border Glow",
                        value: style.border_glow as f64,
                        min: 0.0,
                        max: MAX_BORDER_GLOW as f64,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.border_glow = v as f32),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.background_gradient.is_some()),
                    Slider {
                        label: "Background Shading",
                        value: (style.background_gradient * 100.0) as f64,
                        min: 0.0,
                        max: 100.0,
                        suffix: "%",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.background_gradient = v as f32 / 100.0),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.element_radius.is_some()),
                    Slider {
                        label: "Bar Corner Radius",
                        value: style.element_radius as f64,
                        min: 0.0,
                        max: MAX_CORNER_RADIUS as f64,
                        suffix: "px",
                        tooltip: "Corners of every bar: meters, timers, boss health and bar-mode effects. Metric Overlays can set their own.",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.element_radius = v as f32),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.bar_outline.is_some()),
                    Slider {
                        label: "Bar Outline",
                        value: style.bar_outline as f64,
                        min: 0.0,
                        max: MAX_BORDER_WIDTH as f64,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.bar_outline = v as f32),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.bar_outline_color.is_some()),
                    ColorRow {
                        label: "Outline Color",
                        value: style.bar_outline_color.unwrap_or(style.border_color),
                        disabled: style.bar_outline == 0.0,
                        on_change: move |v| draft.edit(|s| s.frame_style.bar_outline_color = Some(v)),
                    }
                }
                GlobalRow {
                    Check {
                        label: "One Bar Color",
                        checked: style.bar_color.is_some(),
                        tooltip: "Draw every bar in one color instead of its own. Overrides timer colors, class colors and each metric overlay's Bar Color.",
                        on_change: move |on: bool| draft.edit(|s| s.frame_style.bar_color = on.then_some(DEFAULT_BAR_COLOR)),
                    }
                }
                if let Some(color) = style.bar_color {
                    GlobalRow {
                        ColorRow { label: "Bar Color", value: color, on_change: move |v| draft.edit(|s| s.frame_style.bar_color = Some(v)) }
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.bar_track.is_some()),
                    BarTrackRow { value: style.bar_track, on_change: move |v| draft.edit(|s| s.frame_style.bar_track = v) }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.bar_gradient.is_some()),
                    PercentSlider {
                        label: "Bar Gradient",
                        value: style.bar_gradient,
                        min: 0.0,
                        max: (MAX_BAR_GRADIENT * 100.0) as f64,
                        step: 2.0,
                        on_change: move |v| draft.edit(|s| s.frame_style.bar_gradient = v),
                    }
                }
                GlobalRow { owners: owners(&current_settings, |o| o.bar_shine.is_some()),
                    Slider {
                        label: "Bar Shine",
                        value: (style.bar_shine * 100.0) as f64,
                        min: 0.0,
                        max: 100.0,
                        suffix: "%",
                        on_change: move |v: f64| draft.edit(|s| s.frame_style.bar_shine = v as f32 / 100.0),
                    }
                }
                GlobalRow {
                    Check {
                        label: "Centered Titles",
                        checked: style.title_centered,
                        on_change: move |on: bool| draft.edit(|s| s.frame_style.title_centered = on),
                    }
                }
                GlobalRow {
                    Check {
                        label: "Title Band",
                        checked: style.title_band,
                        tooltip: "Put overlay titles on a darker strip instead of over an underline",
                        on_change: move |on: bool| draft.edit(|s| s.frame_style.title_band = on),
                    }
                }
                GlobalRow {
                    Check {
                        label: "Text Outline",
                        checked: style.text_outline,
                        tooltip: "Draw a hard dark outline around overlay text instead of a soft shadow",
                        on_change: move |on: bool| draft.edit(|s| s.frame_style.text_outline = on),
                    }
                }
            }
        }
    }
}

/// Pages with their own value for one global option: All Metrics first, then
/// overlays in selector order, as (selector key, label)
fn owners(s: &OverlaySettings, has: impl Fn(&FrameStyleOverride) -> bool) -> Vec<(&'static str, &'static str)> {
    let set = |key: &str| s.frame_overrides.get(key).is_some_and(&has);
    let layer = set(METRIC_STYLE_KEY).then_some((ALL_METRICS_KEY, "All Metrics"));
    let overlays = OverlayType::all()
        .filter(|kind| set(kind.config_key()))
        .map(|kind| (kind.config_key(), kind.label()));
    layer.into_iter().chain(overlays).collect()
}

/// A global option in the columns of the override rows. When All Metrics or
/// an overlay has its own value, the slot names them and opens the first.
#[component]
fn GlobalRow(#[props(default)] owners: Vec<(&'static str, &'static str)>, children: Element) -> Element {
    let nav = use_context::<StyleNav>();
    let marker = owners.first().map(|&(target, _)| {
        let names = owners.iter().map(|(_, label)| *label).collect::<Vec<_>>().join(", ");
        let icon = if target == ALL_METRICS_KEY {
            "fa-solid fa-chart-simple"
        } else {
            "fa-solid fa-code-branch"
        };
        (
            target,
            icon,
            format!("Not used by {names}, which set their own. Click to open the first."),
        )
    });
    rsx! {
        div { class: "override-row",
            {children}
            if let Some((target, icon, title)) = marker {
                button { class: "override-reset override-follow", title, onclick: move |_| nav.open(target),
                    i { class: icon }
                }
            } else {
                span { class: "override-reset override-global" }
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
            metric: uses_metric_layer(&overlay),
            on_reset: move |_| edit_override(draft, &reset_key, |o| o.text_color = None),
            ColorRow { label, value, on_change: move |v| edit_override(draft, &overlay, |o| o.text_color = Some(v)) }
        }
    }
}

/// One style option an overlay may override; each follows All Overlays until changed
#[derive(Clone, Copy, PartialEq)]
pub enum FrameRow {
    FontScale,
    Opacity,
    ContentOpacity,
    BackgroundColor,
    WindowRadius,
    BarRadius,
    BorderWidth,
    BorderColor,
    BorderGlow,
    Shading,
    BarOutline,
    BarOutlineColor,
    Gradient,
    Shine,
    BarTrack,
}

/// Background, corners and border of the window
pub const WINDOW_ROWS: [FrameRow; 6] = [
    FrameRow::BackgroundColor,
    FrameRow::WindowRadius,
    FrameRow::BorderWidth,
    FrameRow::BorderColor,
    FrameRow::BorderGlow,
    FrameRow::Shading,
];

#[component]
pub fn FrameOverrideRow(draft: SettingsDraft, tab_key: Signal<String>, row: FrameRow) -> Element {
    let s = draft.current();
    let key = tab_key();
    let o = s.frame_overrides.get(&key).cloned().unwrap_or_default();
    let style = s.frame_style_for(&key);
    let px = move |label, value: f32, max: f32, set: fn(&mut FrameStyleOverride, Option<f32>)| {
        rsx! {
            Slider {
                label,
                value: value as f64,
                min: 0.0,
                max: max as f64,
                suffix: "px",
                on_change: move |v: f64| edit_override(draft, &tab_key(), |o| set(o, Some(v as f32))),
            }
        }
    };
    let byte = move |label, value: u8, set: fn(&mut FrameStyleOverride, Option<u8>)| {
        rsx! {
            PercentSlider {
                label,
                value: alpha_share(value),
                min: 0.0,
                max: 100.0,
                step: 1.0,
                on_change: move |v| edit_override(draft, &tab_key(), |o| set(o, Some(alpha_byte(v)))),
            }
        }
    };
    let color = move |label, value, set: fn(&mut FrameStyleOverride, Option<crate::types::Color>)| {
        rsx! {
            ColorRow { label, value, on_change: move |v| edit_override(draft, &tab_key(), |o| set(o, Some(v))) }
        }
    };
    // Under Bar Color on an overlay page; among the window rows in Metric Overlays
    let gradient_label = if tab_key() == METRIC_STYLE_KEY {
        "Bar Gradient"
    } else {
        "Gradient"
    };
    // Whether the overlay has its own value, how to drop it, and the control
    let (custom, reset, control): (bool, fn(&mut FrameStyleOverride), Element) = match row {
        FrameRow::FontScale => (
            o.font_scale.is_some(),
            |o| o.font_scale = None,
            rsx! {
                FontScale { value: style.font_scale, on_change: move |v| edit_override(draft, &tab_key(), |o| o.font_scale = Some(v)) }
            },
        ),
        FrameRow::Opacity => (
            o.opacity.is_some(),
            |o| o.opacity = None,
            byte("Background Opacity", style.opacity, |o, v| o.opacity = v),
        ),
        FrameRow::ContentOpacity => (
            o.content_opacity.is_some(),
            |o| o.content_opacity = None,
            byte("Content Opacity", style.content_opacity, |o, v| o.content_opacity = v),
        ),
        FrameRow::BackgroundColor => (
            o.background_color.is_some(),
            |o| o.background_color = None,
            color("Background Color", style.background_color, |o, v| {
                o.background_color = v
            }),
        ),
        FrameRow::WindowRadius => (
            o.corner_radius.is_some(),
            |o| o.corner_radius = None,
            px(
                "Window Corner Radius",
                style.corner_radius,
                MAX_CORNER_RADIUS,
                |o, v| o.corner_radius = v,
            ),
        ),
        FrameRow::BarRadius => (
            o.element_radius.is_some(),
            |o| o.element_radius = None,
            px("Bar Corner Radius", style.element_radius, MAX_CORNER_RADIUS, |o, v| {
                o.element_radius = v
            }),
        ),
        FrameRow::BorderWidth => (
            o.border_width.is_some(),
            |o| o.border_width = None,
            px("Border Width", style.border_width, MAX_BORDER_WIDTH, |o, v| {
                o.border_width = v
            }),
        ),
        FrameRow::BorderColor => (
            o.border_color.is_some(),
            |o| o.border_color = None,
            color("Border Color", style.border_color, |o, v| o.border_color = v),
        ),
        FrameRow::BorderGlow => (
            o.border_glow.is_some(),
            |o| o.border_glow = None,
            px("Border Glow", style.border_glow, MAX_BORDER_GLOW, |o, v| {
                o.border_glow = v
            }),
        ),
        FrameRow::Shading => (
            o.background_gradient.is_some(),
            |o| o.background_gradient = None,
            rsx! {
                PercentSlider {
                    label: "Background Shading",
                    value: style.background_gradient,
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                    on_change: move |v| edit_override(draft, &tab_key(), |o| o.background_gradient = Some(v)),
                }
            },
        ),
        FrameRow::Gradient => (
            o.bar_gradient.is_some(),
            |o| o.bar_gradient = None,
            rsx! {
                PercentSlider {
                    label: gradient_label,
                    value: style.bar_gradient,
                    min: 0.0,
                    max: (MAX_BAR_GRADIENT * 100.0) as f64,
                    step: 2.0,
                    on_change: move |v| edit_override(draft, &tab_key(), |o| o.bar_gradient = Some(v)),
                }
            },
        ),
        FrameRow::BarOutlineColor => (
            o.bar_outline_color.is_some(),
            |o| o.bar_outline_color = None,
            color(
                "Outline Color",
                style.bar_outline_color.unwrap_or(style.border_color),
                |o, v| o.bar_outline_color = v,
            ),
        ),
        FrameRow::Shine => (
            o.bar_shine.is_some(),
            |o| o.bar_shine = None,
            rsx! {
                PercentSlider {
                    label: "Bar Shine",
                    value: style.bar_shine,
                    min: 0.0,
                    max: 100.0,
                    on_change: move |v| edit_override(draft, &tab_key(), |o| o.bar_shine = Some(v)),
                }
            },
        ),
        FrameRow::BarTrack => (
            o.bar_track.is_some(),
            |o| o.bar_track = None,
            rsx! {
                BarTrackRow { value: style.bar_track, on_change: move |v| edit_override(draft, &tab_key(), |o| o.bar_track = Some(v)) }
            },
        ),
        FrameRow::BarOutline => (
            o.bar_outline.is_some(),
            |o| o.bar_outline = None,
            px("Bar Outline", style.bar_outline, MAX_BORDER_WIDTH, |o, v| {
                o.bar_outline = v
            }),
        ),
    };

    rsx! {
        Override {
            custom,
            metric: uses_metric_layer(&tab_key()),
            on_reset: move |_| edit_override(draft, &tab_key(), reset),
            {control}
        }
    }
}

/// A list overlay's scale; its window size only sets how much fits
#[component]
pub fn ScaleRow(draft: SettingsDraft, tab_key: Signal<String>) -> Element {
    let Some(scale) = draft.current().list_scale(&tab_key()) else {
        return rsx! {};
    };
    rsx! {
        OwnRow {
            Slider {
                label: "Scale",
                value: (scale * 100.0).round() as f64,
                min: (MIN_LIST_SCALE * 100.0) as f64,
                max: (MAX_LIST_SCALE * 100.0) as f64,
                suffix: "%",
                tooltip: "Size of rows, icons and text. For thinner bars with the same text, lower Scale and raise Font Scale. The window size only sets how many rows fit.",
                on_change: move |v: f64| draft.edit(|s| s.set_list_scale(&tab_key(), v as f32 / 100.0)),
            }
        }
    }
}

/// An overlay's font: the global one until changed here
#[component]
pub fn FontOverrideRow(draft: SettingsDraft, tab_key: Signal<String>) -> Element {
    let s = draft.current();
    let key = tab_key();
    let custom = s.frame_overrides.get(&key).is_some_and(|o| o.font_family.is_some());
    let font = s.font_family_for(&key).to_string();

    let mut system_fonts: Signal<Vec<String>> = use_signal(Vec::new);
    use_future(move || async move {
        system_fonts.set(api::list_system_fonts().await);
    });

    rsx! {
        Override {
            custom,
            metric: uses_metric_layer(&key),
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

/// The empty part of each bar
#[component]
fn BarTrackRow(value: BarTrack, on_change: EventHandler<BarTrack>) -> Element {
    let key = match value {
        BarTrack::None => "none",
        BarTrack::Dark => "dark",
        BarTrack::Tinted => "tinted",
    };
    rsx! {
        SelectRow {
            label: "Bar Track",
            tooltip: "The empty part of each bar. Tinted is a dark shade of the bar's color.",
            value: key.to_string(),
            options: vec![("none", "None"), ("dark", "Dark"), ("tinted", "Tinted")],
            on_change: move |v: String| {
                on_change.call(match v.as_str() {
                    "dark" => BarTrack::Dark,
                    "tinted" => BarTrack::Tinted,
                    _ => BarTrack::None,
                })
            },
        }
    }
}
