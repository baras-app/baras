use serde::{Deserialize, Serialize};

use crate::Color;

pub const MAX_CORNER_RADIUS: f32 = 16.0;
pub const MAX_BORDER_WIDTH: f32 = 4.0;
pub const MAX_BORDER_GLOW: f32 = 8.0;
pub const MAX_BAR_GRADIENT: f32 = 0.6;
/// The fixed gradient bars had before it was a setting
pub const DEFAULT_BAR_GRADIENT: f32 = 0.32;

pub(crate) fn unmigrated_bar_gradient() -> f32 {
    -1.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarTrack {
    None,
    #[default]
    Dark,
    Tinted,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameStyle {
    /// Alpha is ignored in favor of `opacity`
    pub background_color: Color,
    pub opacity: u8,
    /// Bars, fills, outlines and icons; text stays opaque for readability
    pub content_opacity: u8,
    pub border_color: Color,
    /// 0 = none
    pub border_width: f32,
    /// At base size; scales with the window
    pub corner_radius: f32,
    /// Bars inside every overlay, at base size
    pub element_radius: f32,
    /// 0.0 = flat
    pub background_gradient: f32,
    /// 0 = none
    pub border_glow: f32,
    /// 0 = none
    pub bar_outline: f32,
    /// `None` only in configs from before it existed, until `migrate_legacy` copies the border color
    #[serde(default)]
    pub bar_outline_color: Option<Color>,
    /// Replaces each bar's own; `None` = off
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_color: Option<Color>,
    pub bar_track: BarTrack,
    #[serde(skip_serializing, rename = "bar_track_tint")]
    pub legacy_bar_track_tint: Option<bool>,
    /// 0.0 = none
    pub bar_shine: f32,
    /// 0.0 = flat; negative marks a config from before it existed (`migrate_bar_gradient`)
    #[serde(default = "unmigrated_bar_gradient")]
    pub bar_gradient: f32,
    pub title_centered: bool,
    pub title_band: bool,
    pub text_outline: bool,
    /// Alerts and raid frames keep their own colors
    pub text_color: Color,
    /// 0.3 - 3.0, for overlays in `OverlayType::has_font_scale`
    pub font_scale: f32,
    /// Background only behind the content
    pub dynamic_background: bool,
}

impl Default for FrameStyle {
    fn default() -> Self {
        Self {
            background_color: [30, 30, 30, 255],
            opacity: 80,
            content_opacity: 255,
            border_color: [128, 128, 128, 255],
            border_width: 0.0,
            corner_radius: 6.0,
            element_radius: 2.0,
            background_gradient: 0.0,
            border_glow: 0.0,
            bar_outline: 0.0,
            bar_outline_color: Some([128, 128, 128, 255]),
            bar_color: None,
            bar_track: BarTrack::Dark,
            legacy_bar_track_tint: None,
            bar_shine: 0.0,
            bar_gradient: DEFAULT_BAR_GRADIENT,
            title_centered: false,
            title_band: false,
            text_outline: false,
            text_color: crate::appearance::overlay_colors::WHITE,
            font_scale: 1.0,
            dynamic_background: false,
        }
    }
}

/// `None` inherits the global value
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameStyleOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_opacity: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_gradient: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_glow: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_outline: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_outline_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_gradient: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_shine: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_track: Option<BarTrack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_background: Option<bool>,
}

impl FrameStyleOverride {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl FrameStyle {
    pub fn with_override(self, o: &FrameStyleOverride) -> Self {
        // Destructured so a new override field fails to compile until it is applied here
        let FrameStyleOverride {
            background_color,
            opacity,
            content_opacity,
            border_color,
            border_width,
            corner_radius,
            element_radius,
            background_gradient,
            border_glow,
            bar_outline,
            bar_outline_color,
            bar_gradient,
            bar_shine,
            bar_track,
            // Not part of the drawn style: `OverlaySettings::font_family_for` resolves it
            font_family: _,
            text_color,
            font_scale,
            dynamic_background,
        } = o;
        Self {
            background_color: background_color.unwrap_or(self.background_color),
            opacity: opacity.unwrap_or(self.opacity),
            content_opacity: content_opacity.unwrap_or(self.content_opacity),
            border_color: border_color.unwrap_or(self.border_color),
            border_width: border_width.unwrap_or(self.border_width),
            corner_radius: corner_radius.unwrap_or(self.corner_radius),
            element_radius: element_radius.unwrap_or(self.element_radius),
            background_gradient: background_gradient.unwrap_or(self.background_gradient),
            border_glow: border_glow.unwrap_or(self.border_glow),
            bar_outline: bar_outline.unwrap_or(self.bar_outline),
            bar_outline_color: bar_outline_color.or(self.bar_outline_color),
            bar_gradient: bar_gradient.unwrap_or(self.bar_gradient),
            bar_shine: bar_shine.unwrap_or(self.bar_shine),
            bar_track: bar_track.unwrap_or(self.bar_track),
            text_color: text_color.unwrap_or(self.text_color),
            font_scale: font_scale.unwrap_or(self.font_scale),
            dynamic_background: dynamic_background.unwrap_or(self.dynamic_background),
            ..self
        }
    }
}
