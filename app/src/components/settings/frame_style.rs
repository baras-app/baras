//! `StyleRow` edits one option on All Overlays (global), All Metrics and an overlay page (an override that follows the layer below until changed).

use baras_types::frame_style::{MAX_BAR_GRADIENT, MAX_BORDER_GLOW, MAX_BORDER_WIDTH, MAX_CORNER_RADIUS};
use baras_types::{
    BarTrack, FrameStyle, FrameStyleOverride, MAX_LIST_SCALE, METRIC_STYLE_KEY, MIN_LIST_SCALE, StylePreset,
    uses_metric_layer,
};
use dioxus::prelude::*;

use crate::components::Slider;
use crate::components::font_select::FontSelect;
use crate::types::{Color, OverlaySettings, OverlayType};

use super::draft::SettingsDraft;
use super::widgets::{
    Check, ColorRow, Override, OwnRow, PercentSlider, Row, SelectRow, StyleNav, alpha_byte, alpha_share,
};
use super::{ALL_METRICS_KEY, ALL_OVERLAYS_KEY};

const DEFAULT_BAR_COLOR: [u8; 4] = [78, 136, 172, 255];

// ─────────────────────────────────────────────────────────────────────────────
// Options
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum FrameRow {
    Font,
    FontScale,
    TextColor,
    Opacity,
    ContentOpacity,
    BackgroundColor,
    WindowRadius,
    BorderWidth,
    BorderColor,
    BorderGlow,
    Shading,
    BarRadius,
    BarOutline,
    BarOutlineColor,
    BarTrack,
    Gradient,
    Shine,
    DynamicBackground,
}

pub const WINDOW_ROWS: [FrameRow; 6] = [
    FrameRow::BackgroundColor,
    FrameRow::WindowRadius,
    FrameRow::BorderWidth,
    FrameRow::BorderColor,
    FrameRow::BorderGlow,
    FrameRow::Shading,
];

#[derive(Clone, Copy, PartialEq)]
enum Control {
    Px(f32),
    /// Min, max and step in percent
    Percent(f64, f64, f64),
    /// 0-255 shown as a percentage
    Alpha,
    Color,
    Track,
    Font,
    Toggle,
}

#[derive(Clone, PartialEq)]
enum Value {
    F32(f32),
    U8(u8),
    Color(Color),
    Track(BarTrack),
    Font(String),
    Bool(bool),
}

impl Value {
    /// Sliders show whole percents: a stored 1.3026 or byte 200 can't be entered again exactly
    fn shows_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::F32(a), Self::F32(b)) => percent(*a) == percent(*b),
            (Self::U8(a), Self::U8(b)) => percent(alpha_share(*a)) == percent(alpha_share(*b)),
            _ => self == other,
        }
    }
}

fn percent(share: f32) -> f32 {
    (share * 100.0).round()
}

enum Slot<'a> {
    F32(&'a mut Option<f32>),
    U8(&'a mut Option<u8>),
    Color(&'a mut Option<Color>),
    Track(&'a mut Option<BarTrack>),
    Font(&'a mut Option<String>),
    Bool(&'a mut Option<bool>),
}

impl Slot<'_> {
    fn is_set(&self) -> bool {
        match self {
            Self::F32(v) => v.is_some(),
            Self::U8(v) => v.is_some(),
            Self::Color(v) => v.is_some(),
            Self::Track(v) => v.is_some(),
            Self::Font(v) => v.is_some(),
            Self::Bool(v) => v.is_some(),
        }
    }

    fn clear(self) {
        match self {
            Self::F32(v) => *v = None,
            Self::U8(v) => *v = None,
            Self::Color(v) => *v = None,
            Self::Track(v) => *v = None,
            Self::Font(v) => *v = None,
            Self::Bool(v) => *v = None,
        }
    }

    fn set(self, value: Value) {
        match (self, value) {
            (Self::F32(v), Value::F32(x)) => *v = Some(x),
            (Self::U8(v), Value::U8(x)) => *v = Some(x),
            (Self::Color(v), Value::Color(x)) => *v = Some(x),
            (Self::Track(v), Value::Track(x)) => *v = Some(x),
            (Self::Font(v), Value::Font(x)) => *v = Some(x),
            (Self::Bool(v), Value::Bool(x)) => *v = Some(x),
            _ => {}
        }
    }
}

impl FrameRow {
    fn meta(self) -> (&'static str, Control, &'static str) {
        use Control::*;
        match self {
            Self::Font => ("Font", Font, ""),
            Self::FontScale => (
                "Font Scale",
                Percent(30.0, 300.0, 10.0),
                "Text size of every overlay except Alerts, Notes, Raid Frames and Enemy Frames.",
            ),
            Self::TextColor => ("Font Color", Color, ""),
            Self::Opacity => ("Background Opacity", Alpha, ""),
            Self::ContentOpacity => (
                "Content Opacity",
                Alpha,
                "How solid the bars and icons are. Text stays solid.",
            ),
            Self::BackgroundColor => ("Background Color", Color, ""),
            Self::WindowRadius => ("Window Corner Radius", Px(MAX_CORNER_RADIUS), ""),
            Self::BorderWidth => ("Border Width", Px(MAX_BORDER_WIDTH), ""),
            Self::BorderColor => ("Border Color", Color, ""),
            Self::BorderGlow => ("Border Glow", Px(MAX_BORDER_GLOW), ""),
            Self::Shading => ("Background Shading", Percent(0.0, 100.0, 1.0), ""),
            Self::BarRadius => (
                "Bar Corner Radius",
                Px(MAX_CORNER_RADIUS),
                "Corners of every bar: meters, timers, boss health and bar-mode effects.",
            ),
            Self::BarOutline => ("Bar Outline", Px(MAX_BORDER_WIDTH), ""),
            Self::BarOutlineColor => ("Outline Color", Color, ""),
            Self::BarTrack => (
                "Bar Track",
                Track,
                "The empty part of each bar. Tinted is a dark shade of the bar's color.",
            ),
            Self::Gradient => (
                "Bar Gradient",
                Percent(0.0, f64::from(MAX_BAR_GRADIENT) * 100.0, 2.0),
                "",
            ),
            Self::Shine => ("Bar Shine", Percent(0.0, 100.0, 5.0), ""),
            Self::DynamicBackground => ("Dynamic Background", Toggle, "Background fits displayed content"),
        }
    }

    /// The label on a given page: an overlay's page lists Gradient under its bar color
    fn label(self, key: &str) -> &'static str {
        let on_overlay = OverlayType::from_config_key(key).is_some();
        match self {
            Self::Gradient if on_overlay => "Gradient",
            Self::Font if key == ALL_OVERLAYS_KEY => "Overlay Font",
            _ => self.meta().0,
        }
    }

    fn value(self, s: &OverlaySettings, key: &str) -> Value {
        let st = s.frame_style_for(key);
        match self {
            Self::Font => Value::Font(s.font_family_for(key).to_string()),
            Self::FontScale => Value::F32(st.font_scale),
            Self::TextColor => Value::Color(st.text_color),
            Self::Opacity => Value::U8(st.opacity),
            Self::ContentOpacity => Value::U8(st.content_opacity),
            Self::BackgroundColor => Value::Color(st.background_color),
            Self::WindowRadius => Value::F32(st.corner_radius),
            Self::BorderWidth => Value::F32(st.border_width),
            Self::BorderColor => Value::Color(st.border_color),
            Self::BorderGlow => Value::F32(st.border_glow),
            Self::Shading => Value::F32(st.background_gradient),
            Self::BarRadius => Value::F32(st.element_radius),
            Self::BarOutline => Value::F32(st.bar_outline),
            Self::BarOutlineColor => Value::Color(st.bar_outline_color.unwrap_or(st.border_color)),
            Self::BarTrack => Value::Track(st.bar_track),
            Self::Gradient => Value::F32(st.bar_gradient),
            Self::Shine => Value::F32(st.bar_shine),
            Self::DynamicBackground => Value::Bool(st.dynamic_background),
        }
    }

    fn slot(self, o: &mut FrameStyleOverride) -> Slot<'_> {
        match self {
            Self::Font => Slot::Font(&mut o.font_family),
            Self::FontScale => Slot::F32(&mut o.font_scale),
            Self::TextColor => Slot::Color(&mut o.text_color),
            Self::Opacity => Slot::U8(&mut o.opacity),
            Self::ContentOpacity => Slot::U8(&mut o.content_opacity),
            Self::BackgroundColor => Slot::Color(&mut o.background_color),
            Self::WindowRadius => Slot::F32(&mut o.corner_radius),
            Self::BorderWidth => Slot::F32(&mut o.border_width),
            Self::BorderColor => Slot::Color(&mut o.border_color),
            Self::BorderGlow => Slot::F32(&mut o.border_glow),
            Self::Shading => Slot::F32(&mut o.background_gradient),
            Self::BarRadius => Slot::F32(&mut o.element_radius),
            Self::BarOutline => Slot::F32(&mut o.bar_outline),
            Self::BarOutlineColor => Slot::Color(&mut o.bar_outline_color),
            Self::BarTrack => Slot::Track(&mut o.bar_track),
            Self::Gradient => Slot::F32(&mut o.bar_gradient),
            Self::Shine => Slot::F32(&mut o.bar_shine),
            Self::DynamicBackground => Slot::Bool(&mut o.dynamic_background),
        }
    }

    pub fn is_set(self, o: &FrameStyleOverride) -> bool {
        self.slot(&mut o.clone()).is_set()
    }

    fn disabled(self, st: &FrameStyle) -> bool {
        match self {
            Self::BorderColor => st.border_width == 0.0 && st.border_glow == 0.0,
            Self::BarOutlineColor => st.bar_outline == 0.0,
            _ => false,
        }
    }

    /// All Overlays sets the global style, any other page its override (dropped once nothing is overridden)
    fn write(self, s: &mut OverlaySettings, key: &str, value: Option<Value>) {
        if key == ALL_OVERLAYS_KEY {
            let Some(value) = value else { return };
            if let Value::Font(family) = value {
                s.overlay_font_family = family;
                return;
            }
            let mut o = FrameStyleOverride::default();
            self.slot(&mut o).set(value);
            s.frame_style = s.frame_style.with_override(&o);
            return;
        }
        let o = s.frame_overrides.entry(key.to_string()).or_default();
        match value {
            Some(value) => self.slot(o).set(value),
            None => self.slot(o).clear(),
        }
        if o.is_empty() {
            s.frame_overrides.remove(key);
        }
    }

    /// Back at the shared value, a row not saved as an override follows it again
    fn write_or_follow(self, s: &mut OverlaySettings, key: &str, value: Value, draft: SettingsDraft) {
        self.write(s, key, None);
        let (saved, saved_own) = draft.with_saved(|s| {
            let own = s.frame_overrides.get(key).is_some_and(|o| self.is_set(o));
            (self.value(s, key), own)
        });
        if key == ALL_OVERLAYS_KEY || saved_own || !self.value(s, key).shows_same(&value) {
            let value = if saved.shows_same(&value) { saved } else { value };
            self.write(s, key, Some(value));
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Rows
// ─────────────────────────────────────────────────────────────────────────────

/// On All Overlays the marker names the pages with their own value
#[component]
pub fn StyleRow(
    draft: SettingsDraft,
    tab_key: Signal<String>,
    row: FrameRow,
    #[props(default)] label: Option<&'static str>,
) -> Element {
    let s = draft.current();
    let key = tab_key();
    let global = key == ALL_OVERLAYS_KEY;
    let (_, control, tooltip) = row.meta();
    let label = label.unwrap_or(row.label(&key));
    // Font Scale's tooltip lists the overlays without it: only All Overlays needs that
    let tooltip = if global || row != FrameRow::FontScale {
        tooltip
    } else {
        ""
    };
    let disabled = row.disabled(&s.frame_style_for(&key));
    let set = move |v: Value| draft.edit(|s| row.write_or_follow(s, &tab_key(), v, draft));

    let field = match (control, row.value(&s, &key)) {
        (Control::Px(max), Value::F32(value)) => rsx! {
            Slider {
                label,
                value: value as f64,
                min: 0.0,
                max: max as f64,
                suffix: "px",
                tooltip,
                on_change: move |v: f64| set(Value::F32(v as f32)),
            }
        },
        (Control::Percent(min, max, step), Value::F32(value)) => rsx! {
            PercentSlider { label, value, min, max, step, tooltip, on_change: move |v| set(Value::F32(v)) }
        },
        (Control::Alpha, Value::U8(value)) => rsx! {
            PercentSlider {
                label,
                value: alpha_share(value),
                min: 0.0,
                max: 100.0,
                step: 1.0,
                tooltip,
                on_change: move |v| set(Value::U8(alpha_byte(v))),
            }
        },
        (Control::Color, Value::Color(value)) => rsx! {
            ColorRow { label, value, disabled, on_change: move |v| set(Value::Color(v)) }
        },
        (Control::Track, Value::Track(value)) => rsx! {
            BarTrackRow { label, tooltip, value, on_change: move |v| set(Value::Track(v)) }
        },
        (Control::Font, Value::Font(value)) => rsx! {
            Row { label, FontSelect { value, on_change: move |v| set(Value::Font(v)) } }
        },
        (Control::Toggle, Value::Bool(checked)) => rsx! {
            Check { label, checked, tooltip, on_change: move |v| set(Value::Bool(v)) }
        },
        _ => rsx! {},
    };

    if global {
        return rsx! {
            GlobalRow { owners: owners(&s, row), {field} }
        };
    }
    let custom = s.frame_overrides.get(&key).is_some_and(|o| row.is_set(o));
    rsx! {
        Override {
            custom,
            metric: uses_metric_layer(&key),
            on_reset: move |_| draft.edit(|s| row.write(s, &tab_key(), None)),
            {field}
        }
    }
}

#[component]
pub fn FrameStyleSection(draft: SettingsDraft) -> Element {
    let style = draft.current().frame_style;
    let tab_key = use_signal(|| ALL_OVERLAYS_KEY.to_string());
    let row = move |row: FrameRow| rsx! { StyleRow { draft, tab_key, row } };
    let check = move |label: &'static str, checked: bool, tooltip: &'static str, f: fn(&mut FrameStyle, bool)| {
        rsx! {
            GlobalRow {
                Check { label, checked, tooltip, on_change: move |on: bool| draft.edit(|s| f(&mut s.frame_style, on)) }
            }
        }
    };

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
            for r in [FrameRow::Font, FrameRow::Opacity, FrameRow::DynamicBackground, FrameRow::ContentOpacity, FrameRow::BackgroundColor, FrameRow::TextColor, FrameRow::FontScale] {
                {row(r)}
            }
            details { class: "collapsible",
                summary { class: "collapsible-summary", "Customize Style" }
                for r in [FrameRow::WindowRadius, FrameRow::BorderWidth, FrameRow::BorderColor, FrameRow::BorderGlow, FrameRow::Shading, FrameRow::BarRadius, FrameRow::BarOutline, FrameRow::BarOutlineColor] {
                    {row(r)}
                }
                {check(
                    "One Bar Color",
                    style.bar_color.is_some(),
                    "Draw every bar in one color instead of its own. Overrides timer colors, class colors and each metric overlay's Bar Color.",
                    |st, on| st.bar_color = on.then_some(DEFAULT_BAR_COLOR),
                )}
                if let Some(color) = style.bar_color {
                    GlobalRow {
                        ColorRow { label: "Bar Color", value: color, on_change: move |v| draft.edit(|s| s.frame_style.bar_color = Some(v)) }
                    }
                }
                for r in [FrameRow::BarTrack, FrameRow::Gradient, FrameRow::Shine] {
                    {row(r)}
                }
                {check("Centered Titles", style.title_centered, "", |st, on| st.title_centered = on)}
                {check(
                    "Title Band",
                    style.title_band,
                    "Put overlay titles on a darker strip instead of over an underline",
                    |st, on| st.title_band = on,
                )}
                {check(
                    "Text Outline",
                    style.text_outline,
                    "Draw a hard dark outline around overlay text instead of a soft shadow",
                    |st, on| st.text_outline = on,
                )}
            }
        }
    }
}

/// All Metrics first, then overlays in selector order
fn owners(s: &OverlaySettings, row: FrameRow) -> Vec<(&'static str, &'static str)> {
    let set = |key: &str| s.frame_overrides.get(key).is_some_and(|o| row.is_set(o));
    let layer = set(METRIC_STYLE_KEY).then_some((ALL_METRICS_KEY, "All Metrics"));
    let overlays = OverlayType::all()
        .filter(|kind| set(kind.config_key()))
        .map(|kind| (kind.config_key(), kind.label()));
    layer.into_iter().chain(overlays).collect()
}

/// When All Metrics or an overlay has its own value, the slot names them and opens the first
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
            format!("{names} set this on their own page. Click to open the first."),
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
                value: percent(scale) as f64,
                min: (MIN_LIST_SCALE * 100.0) as f64,
                max: (MAX_LIST_SCALE * 100.0) as f64,
                suffix: "%",
                tooltip: "Size of rows, icons and text. The window size only sets how many rows fit. For thinner bars with the same text, lower Scale and raise Font Scale.",
                on_change: move |v: f64| {
                    let key = tab_key();
                    let saved = draft.with_saved(|s| s.list_scale(&key)).filter(|s| percent(*s) == v as f32);
                    draft.edit(|s| s.set_list_scale(&key, saved.unwrap_or(v as f32 / 100.0)));
                },
            }
        }
    }
}

#[component]
fn BarTrackRow(
    label: &'static str,
    tooltip: &'static str,
    value: BarTrack,
    on_change: EventHandler<BarTrack>,
) -> Element {
    let key = match value {
        BarTrack::None => "none",
        BarTrack::Dark => "dark",
        BarTrack::Tinted => "tinted",
    };
    rsx! {
        SelectRow {
            label,
            tooltip,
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
