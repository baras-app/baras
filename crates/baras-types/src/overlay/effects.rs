use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Effects A/B/C Overlay Config (consolidated personal effects)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectsConfig {
    #[serde(default, skip_serializing, rename = "icon_size")]
    pub legacy_icon_size: Option<u8>,
    #[serde(default)]
    pub layout: EffectsLayout,
    #[serde(default, skip_serializing, rename = "layout_vertical")]
    pub legacy_layout_vertical: Option<bool>,
    #[serde(default, skip_serializing, rename = "layout_bar")]
    pub legacy_layout_bar: Option<bool>,
    #[serde(default)]
    pub show_effect_names: bool,
    #[serde(default = "default_true")]
    pub show_countdown: bool,
    #[serde(default)]
    pub stack_priority: bool,
    /// Icon layouts only, in unscaled pixels
    #[serde(default = "default_icon_spacing")]
    pub icon_spacing: f32,
    #[serde(default)]
    pub show_header: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// Bar layout only
    /// Pre-merge Bar Border: read once by `migrate_bar_border`
    #[serde(default, skip_serializing, rename = "show_border")]
    pub legacy_show_border: Option<bool>,
    #[serde(default, skip_serializing, rename = "border_color")]
    pub legacy_border_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectsLayout {
    #[default]
    Horizontal,
    Vertical,
    Bar,
}

impl EffectsConfig {
    /// Bar Mode won over Vertical Layout
    pub fn migrate_layout(&mut self) {
        let (vertical, bar) = (self.legacy_layout_vertical.take(), self.legacy_layout_bar.take());
        if bar == Some(true) {
            self.layout = EffectsLayout::Bar;
        } else if vertical == Some(true) {
            self.layout = EffectsLayout::Vertical;
        }
    }
}

pub const MAX_ICON_SPACING: f32 = 60.0;

fn default_icon_spacing() -> f32 {
    4.0
}

/// At 100% scale
pub const EFFECTS_ICON_SIZE: f32 = 32.0;
/// At 100% scale
pub const DOT_ICON_SIZE: f32 = 20.0;

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            legacy_icon_size: None,
            layout: EffectsLayout::Horizontal,
            legacy_layout_vertical: None,
            legacy_layout_bar: None,
            show_effect_names: false,
            show_countdown: true,
            stack_priority: false,
            icon_spacing: default_icon_spacing(),
            show_header: false,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
            stack_from_bottom: false,
            legacy_show_border: None,
            legacy_border_color: None,
            legacy_bar_gradient: None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Cooldown Tracker Overlay Config
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CooldownTrackerConfig {
    #[serde(default, skip_serializing, rename = "icon_size")]
    pub legacy_icon_size: Option<u8>,
    #[serde(default = "default_true")]
    pub show_ability_names: bool,
    #[serde(default = "default_true")]
    pub sort_by_remaining: bool,
    #[serde(default)]
    pub show_header: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default)]
    pub layout_bar: bool,
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// Bar layout only
    /// Pre-merge Bar Border: read once by `migrate_bar_border`
    #[serde(default, skip_serializing, rename = "show_border")]
    pub legacy_show_border: Option<bool>,
    #[serde(default, skip_serializing, rename = "border_color")]
    pub legacy_border_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

impl Default for CooldownTrackerConfig {
    fn default() -> Self {
        Self {
            legacy_icon_size: None,
            show_ability_names: true,
            sort_by_remaining: true,
            show_header: false,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
            layout_bar: false,
            stack_from_bottom: false,
            legacy_show_border: None,
            legacy_border_color: None,
            legacy_bar_gradient: None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// DOT Tracker Overlay Config
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DotTrackerConfig {
    #[serde(default, skip_serializing, rename = "icon_size")]
    pub legacy_icon_size: Option<u8>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// Bar layout only
    #[serde(default)]
    pub show_effect_names: bool,
    #[serde(default)]
    pub show_source_name: bool,
    #[serde(default)]
    pub show_header: bool,
    #[serde(default = "default_true")]
    pub show_countdown: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// Icon layout only
    #[serde(default)]
    pub right_align_icons: bool,
    #[serde(default)]
    pub layout_bar: bool,
    /// Bar layout only
    /// Pre-merge Bar Border: read once by `migrate_bar_border`
    #[serde(default, skip_serializing, rename = "show_border")]
    pub legacy_show_border: Option<bool>,
    #[serde(default, skip_serializing, rename = "border_color")]
    pub legacy_border_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

impl Default for DotTrackerConfig {
    fn default() -> Self {
        Self {
            legacy_icon_size: None,
            legacy_font_color: None,
            show_effect_names: false,
            show_source_name: false,
            show_header: false,
            show_countdown: true,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
            stack_from_bottom: false,
            right_align_icons: false,
            layout_bar: false,
            legacy_show_border: None,
            legacy_border_color: None,
            legacy_bar_gradient: None,
        }
    }
}
