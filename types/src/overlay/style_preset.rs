//! One-click looks: the global window style (text color included) and metric
//! bar shape together. Per-overlay overrides are left untouched; only Default,
//! StarParse and Details set metric bar colors and icons, and StarParse and
//! Details the row text (which Default puts back). Details also turns on Show
//! Rank, which Default and StarParse turn off. A preset also clears the metric
//! layer's bar values and sets every Bar Border (on only for Default).

use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};
use crate::Color;
use crate::appearance::default_bar_gap;
use crate::appearance::overlay_colors::{self, WHITE};
use crate::appearance::{ClassIconMode, OverlayAppearanceConfig};
use crate::frame_style::{BarTrack, FrameStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylePreset {
    /// The app defaults, with discipline icons and class colored metric bars
    Default,
    /// Dark blue glass panel with a glowing cyan edge and outlined bars
    Parsec,
    /// Dark slate panel with square, solid bars packed tight
    StarParse,
    /// Near-black panel with a title band and flat class colored bars, Details! style
    Details,
    /// See-through panel with outlined, rounded bars
    Glass,
    /// No background, border or bar shading
    Transparent,
}

/// Parsec's golden text
const GOLD: Color = [255, 214, 80, 255];

/// Everything a preset sets, in one place so each look reads as a row
struct Look {
    text: Color,
    bar: Option<Color>,
    background: Color,
    opacity: u8,
    content_opacity: u8,
    border: Color,
    border_width: f32,
    border_glow: f32,
    background_gradient: f32,
    window_radius: f32,
    element_radius: f32,
    bar_outline: f32,
    metric_gap: f32,
    bar_gradient: f32,
    track_tint: bool,
    shine: f32,
    title_centered: bool,
    title_band: bool,
}

impl StylePreset {
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Parsec,
        Self::StarParse,
        Self::Details,
        Self::Glass,
        Self::Transparent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Parsec => "Parsec",
            Self::StarParse => "StarParse",
            Self::Details => "Details",
            Self::Glass => "Glass",
            Self::Transparent => "Transparent",
        }
    }

    fn look(self) -> Look {
        let d = FrameStyle::default();
        match self {
            Self::Default => Look {
                text: WHITE,
                bar: None,
                background: d.background_color,
                opacity: d.opacity,
                content_opacity: d.content_opacity,
                border: d.border_color,
                border_width: d.border_width,
                border_glow: d.border_glow,
                background_gradient: d.background_gradient,
                window_radius: d.corner_radius,
                element_radius: d.element_radius,
                bar_outline: d.bar_outline,
                metric_gap: default_bar_gap(),
                bar_gradient: d.bar_gradient,
                track_tint: false,
                shine: 0.0,
                title_centered: false,
                title_band: false,
            },
            Self::Parsec => Look {
                text: GOLD,
                bar: Some([78, 136, 172, 255]),
                background: [16, 48, 70, 255],
                opacity: 215,
                content_opacity: 225,
                border: [110, 200, 235, 255],
                border_width: 1.5,
                border_glow: 6.0,
                background_gradient: 0.6,
                window_radius: 4.0,
                element_radius: 3.0,
                bar_outline: 1.0,
                metric_gap: 2.0,
                bar_gradient: 0.2,
                track_tint: false,
                shine: 0.0,
                title_centered: true,
                title_band: false,
            },
            Self::StarParse => Look {
                text: WHITE,
                bar: None,
                background: [18, 22, 28, 255],
                opacity: 210,
                content_opacity: 255,
                border: [70, 80, 92, 255],
                border_width: 0.0,
                border_glow: 0.0,
                background_gradient: 0.0,
                window_radius: 0.0,
                element_radius: 0.0,
                bar_outline: 0.0,
                metric_gap: 1.0,
                bar_gradient: 0.0,
                track_tint: true,
                shine: 0.0,
                title_centered: true,
                title_band: true,
            },
            Self::Details => Look {
                text: WHITE,
                bar: None,
                background: [26, 26, 28, 255],
                opacity: 215,
                content_opacity: 255,
                border: [0, 0, 0, 255],
                border_width: 0.0,
                border_glow: 0.0,
                background_gradient: 0.0,
                window_radius: 0.0,
                element_radius: 0.0,
                bar_outline: 0.0,
                metric_gap: 1.0,
                bar_gradient: 0.12,
                track_tint: false,
                shine: 0.3,
                title_centered: false,
                title_band: true,
            },
            Self::Glass => Look {
                text: WHITE,
                bar: None,
                background: [20, 24, 32, 255],
                opacity: 80,
                content_opacity: 210,
                border: [255, 255, 255, 48],
                border_width: 1.0,
                border_glow: 0.0,
                background_gradient: 0.4,
                window_radius: 10.0,
                element_radius: 6.0,
                bar_outline: 1.0,
                metric_gap: 3.0,
                bar_gradient: 0.2,
                track_tint: false,
                shine: 0.0,
                title_centered: false,
                title_band: false,
            },
            Self::Transparent => Look {
                text: WHITE,
                bar: None,
                background: d.background_color,
                opacity: 0,
                content_opacity: 255,
                border: d.border_color,
                border_width: 0.0,
                border_glow: 0.0,
                background_gradient: 0.0,
                window_radius: 0.0,
                element_radius: 0.0,
                bar_outline: 0.0,
                metric_gap: 2.0,
                bar_gradient: 0.0,
                track_tint: false,
                shine: 0.0,
                title_centered: false,
                title_band: false,
            },
        }
    }

    pub fn apply(self, s: &mut OverlaySettings) {
        let l = self.look();
        s.frame_style = FrameStyle {
            background_color: l.background,
            opacity: l.opacity,
            content_opacity: l.content_opacity,
            border_color: l.border,
            bar_outline_color: Some(l.border),
            border_width: l.border_width,
            corner_radius: l.window_radius,
            element_radius: l.element_radius,
            background_gradient: l.background_gradient,
            border_glow: l.border_glow,
            bar_outline: l.bar_outline,
            bar_color: l.bar,
            bar_track: if l.track_tint { BarTrack::Tinted } else { BarTrack::None },
            legacy_bar_track_tint: None,
            bar_shine: l.shine,
            bar_gradient: l.bar_gradient,
            title_centered: l.title_centered,
            title_band: l.title_band,
            text_color: l.text,
            // Presets restyle; text size stays the user's
            font_scale: s.frame_style.font_scale,
        };
        // The metric layer's bar values would hide the preset's on the meters
        if let Some(layer) = s.frame_overrides.get_mut(METRIC_STYLE_KEY) {
            layer.element_radius = None;
            layer.bar_track = None;
            layer.bar_gradient = None;
            layer.bar_shine = None;
            layer.bar_outline = None;
            layer.bar_outline_color = None;
        }
        // Bar Border outlines icon and bar together, on top of the preset's Bar
        // Outline; only Default keeps it, as a new install has it
        let row_border = self == Self::Default;
        s.boss_health.show_border = row_border;
        for t in [&mut s.timers_a_overlay, &mut s.timers_b_overlay] {
            t.show_border = row_border;
        }
        for e in [&mut s.effects_a, &mut s.effects_b, &mut s.effects_c] {
            e.show_border = row_border;
        }
        for c in [&mut s.cooldown_tracker, &mut s.cooldown_tracker_b] {
            c.show_border = row_border;
        }
        s.dot_tracker.show_border = row_border;
        s.metric_bar_gap = l.metric_gap;
        match self {
            Self::Default => {
                s.class_icon_mode = ClassIconMode::Discipline;
                for key in MetricType::keys() {
                    let a = metric_appearance(s, key);
                    a.use_class_color = true;
                    a.bar_color = overlay_colors::for_key(key);
                    a.show_rank = false;
                    // Undo a preset's row text; a template the user wrote is left alone
                    if [STARPARSE_TEMPLATE, DETAILS_TEMPLATE].contains(&a.template.as_str()) {
                        a.template = OverlayAppearanceConfig::default_for_type(key).template;
                    }
                }
            }
            Self::StarParse => {
                s.class_icon_mode = ClassIconMode::None;
                for key in MetricType::keys() {
                    let a = metric_appearance(s, key);
                    a.use_class_color = false;
                    a.bar_color = starparse_color(key);
                    a.show_rank = false;
                    a.template = STARPARSE_TEMPLATE.to_string();
                }
            }
            Self::Details => {
                s.class_icon_mode = ClassIconMode::Discipline;
                for key in MetricType::keys() {
                    let a = metric_appearance(s, key);
                    a.use_class_color = true;
                    a.bar_color = overlay_colors::for_key(key);
                    a.template = DETAILS_TEMPLATE.to_string();
                    a.show_rank = true;
                }
            }
            _ => {}
        }
    }
}

/// StarParse's row text: the total, then the rate
const STARPARSE_TEMPLATE: &str = "{total} | {rate}";

/// Details!' row text cut to the rate and share, which fit a narrow meter
const DETAILS_TEMPLATE: &str = "{rate} ({pct})";

/// StarParse's meter colors: red damage, green healing, purple damage taken
fn starparse_color(key: &str) -> Color {
    match key {
        "dps" | "edps" | "bossdps" => [200, 48, 56, 255],
        "hps" | "ehps" | "abs" => [52, 150, 60, 255],
        "dtps" | "edtps" | "incoming_damage" => [140, 70, 170, 255],
        "tps" => [210, 130, 40, 255],
        _ => overlay_colors::for_key(key),
    }
}

/// A metric overlay's stored appearance, created from its defaults if missing
fn metric_appearance<'a>(s: &'a mut OverlaySettings, key: &str) -> &'a mut OverlayAppearanceConfig {
    s.appearances
        .entry(key.to_string())
        .or_insert_with(|| OverlayAppearanceConfig::default_for_type(key))
}
