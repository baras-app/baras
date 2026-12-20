//! Effects A/B/C, cooldown tracker and DOT tracker overlays

use crate::Color;
use crate::overlay::timers::default_overlay_border_color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Effects A/B/C Overlay Config (consolidated personal effects)
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the Effects A, B and C overlays
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectsConfig {
    /// Icon size in pixels
    #[serde(default = "default_icon_size")]
    pub icon_size: u8,
    /// Maximum effects to display
    #[serde(default = "default_max_buffs")]
    pub max_display: u8,
    #[serde(default)]
    pub layout: EffectsLayout,
    /// Pre-`layout` checkboxes; read once by `migrate_layout`
    #[serde(default, skip_serializing, rename = "layout_vertical")]
    pub legacy_layout_vertical: Option<bool>,
    #[serde(default, skip_serializing, rename = "layout_bar")]
    pub legacy_layout_bar: Option<bool>,
    /// Show effect names below/beside icons
    #[serde(default)]
    pub show_effect_names: bool,
    /// Show countdown text on icons
    #[serde(default = "default_true")]
    pub show_countdown: bool,
    /// When true, stacks are shown large and centered; timer is secondary
    #[serde(default)]
    pub stack_priority: bool,
    /// Show header title above overlay
    #[serde(default)]
    pub show_header: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// When true, background shrinks to fit content instead of filling the window
    #[serde(default)]
    pub dynamic_background: bool,
    /// When true, entries stack from the bottom of the overlay window
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// When true (and in bar layout), draw an outline around each entry
    #[serde(default = "default_true")]
    pub show_border: bool,
    /// Color of the per-entry border outline (bar layout only)
    #[serde(default = "default_overlay_border_color")]
    pub border_color: Color,
    /// Pre-`FrameStyle::bar_gradient` toggle; read once by `migrate_bar_gradient`
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

/// Layout direction for effects display
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectsLayout {
    /// Horizontal row of icons
    #[default]
    Horizontal,
    /// Vertical column of icons with text
    Vertical,
    /// Vertically stacked progress bars (timer-style)
    Bar,
}

impl EffectsConfig {
    /// Convert the two layout checkboxes of older setups: Bar Mode won over Vertical Layout
    pub fn migrate_layout(&mut self) {
        let (vertical, bar) = (self.legacy_layout_vertical.take(), self.legacy_layout_bar.take());
        if bar == Some(true) {
            self.layout = EffectsLayout::Bar;
        } else if vertical == Some(true) {
            self.layout = EffectsLayout::Vertical;
        }
    }
}

fn default_icon_size() -> u8 {
    32
}
fn default_max_buffs() -> u8 {
    8
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            icon_size: 32,
            max_display: 8,
            layout: EffectsLayout::Horizontal,
            legacy_layout_vertical: None,
            legacy_layout_bar: None,
            show_effect_names: false,
            show_countdown: true,
            stack_priority: false,
            show_header: false,
            legacy_font_scale: None,
            dynamic_background: false,
            stack_from_bottom: false,
            show_border: true,
            border_color: default_overlay_border_color(),
            legacy_bar_gradient: None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Cooldown Tracker Overlay Config
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the cooldown tracker overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CooldownTrackerConfig {
    /// Icon size in pixels
    #[serde(default = "default_icon_size")]
    pub icon_size: u8,
    /// Maximum cooldowns to display
    #[serde(default = "default_max_cooldowns")]
    pub max_display: u8,
    /// Show ability names
    #[serde(default = "default_true")]
    pub show_ability_names: bool,
    /// Sort by remaining time
    #[serde(default = "default_true")]
    pub sort_by_remaining: bool,
    /// Show header title above overlay
    #[serde(default)]
    pub show_header: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// When true, background shrinks to fit content instead of filling the window
    #[serde(default)]
    pub dynamic_background: bool,
    /// Render cooldowns as stacked progress bars instead of icons
    #[serde(default)]
    pub layout_bar: bool,
    /// When true, entries stack from the bottom of the overlay window
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// When true (and in bar layout), draw an outline around each entry
    #[serde(default = "default_true")]
    pub show_border: bool,
    /// Color of the per-entry border outline (bar layout only)
    #[serde(default = "default_overlay_border_color")]
    pub border_color: Color,
    /// Pre-`FrameStyle::bar_gradient` toggle; read once by `migrate_bar_gradient`
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

fn default_max_cooldowns() -> u8 {
    10
}

impl Default for CooldownTrackerConfig {
    fn default() -> Self {
        Self {
            icon_size: 32,
            max_display: 10,
            show_ability_names: true,
            sort_by_remaining: true,
            show_header: false,
            legacy_font_scale: None,
            dynamic_background: false,
            layout_bar: false,
            stack_from_bottom: false,
            show_border: true,
            border_color: default_overlay_border_color(),
            legacy_bar_gradient: None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// DOT Tracker Overlay Config
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the multi-target DOT tracker overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DotTrackerConfig {
    /// Maximum targets to track simultaneously
    #[serde(default = "default_max_targets")]
    pub max_targets: u8,
    /// Icon size in pixels
    #[serde(default = "default_small_icon")]
    pub icon_size: u8,
    /// Font color for target names
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// Show DOT names in bar labels (bar layout only)
    #[serde(default)]
    pub show_effect_names: bool,
    /// Show source name (who applied)
    #[serde(default)]
    pub show_source_name: bool,
    /// Show header title above overlay
    #[serde(default)]
    pub show_header: bool,
    /// Show countdown timers on icons
    #[serde(default = "default_true")]
    pub show_countdown: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// When true, background shrinks to fit content instead of filling the window
    #[serde(default)]
    pub dynamic_background: bool,
    /// When true, entries stack from the bottom of the overlay window
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// Flush DOT icons against the right edge of the window instead of
    /// starting them after the name column (icon layout only)
    #[serde(default)]
    pub right_align_icons: bool,
    /// Render DOTs as stacked progress bars grouped under target names
    #[serde(default)]
    pub layout_bar: bool,
    /// When true (and in bar layout), draw an outline around each entry
    #[serde(default = "default_true")]
    pub show_border: bool,
    /// Color of the per-entry border outline (bar layout only)
    #[serde(default = "default_overlay_border_color")]
    pub border_color: Color,
    /// Pre-`FrameStyle::bar_gradient` toggle; read once by `migrate_bar_gradient`
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

fn default_max_targets() -> u8 {
    6
}
fn default_small_icon() -> u8 {
    20
}

impl Default for DotTrackerConfig {
    fn default() -> Self {
        Self {
            max_targets: 6,
            icon_size: 20,
            legacy_font_color: None,
            show_effect_names: false,
            show_source_name: false,
            show_header: false,
            show_countdown: true,
            legacy_font_scale: None,
            dynamic_background: false,
            stack_from_bottom: false,
            right_align_icons: false,
            layout_bar: false,
            show_border: true,
            border_color: default_overlay_border_color(),
            legacy_bar_gradient: None,
        }
    }
}
