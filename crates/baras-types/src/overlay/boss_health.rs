use crate::overlay::timers::default_overlay_border_color;
use crate::serde_defaults::{default_scaling_factor, default_true};
use crate::{Color, overlay_colors};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Boss Health Settings
// ─────────────────────────────────────────────────────────────────────────────

/// Space is always reserved while icons are enabled so landing effects never resize; beside the bar only a few slots
/// fit
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconPosition {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossHealthConfig {
    #[serde(default = "default_boss_bar_color")]
    pub bar_color: Color,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default = "default_true")]
    pub show_percent: bool,
    #[serde(default = "default_true")]
    pub show_target: bool,
    #[serde(default = "default_true")]
    pub show_hp_value: bool,
    #[serde(default = "default_true")]
    pub show_hp_markers: bool,
    #[serde(default = "default_true")]
    pub show_shield: bool,
    #[serde(default)]
    pub show_icons: bool,
    #[serde(default)]
    pub icon_position: IconPosition,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// Scales gutter text and, more gently, bar height (0.5 - 2.0)
    #[serde(default = "default_scaling_factor", alias = "target_scale")]
    pub lower_bar_scale: f32,
    /// 0.5 - 2.0
    #[serde(default = "default_scaling_factor")]
    pub icon_scale: f32,
    #[serde(default, skip_serializing, rename = "visible_bosses")]
    pub legacy_visible_bosses: Option<u32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default = "default_true")]
    pub clear_after_combat: bool,
    #[serde(default = "default_true")]
    pub show_border: bool,
    #[serde(default = "default_overlay_border_color")]
    pub border_color: Color,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
}

fn default_boss_bar_color() -> Color {
    overlay_colors::BOSS_BAR
}

impl Default for BossHealthConfig {
    fn default() -> Self {
        Self {
            bar_color: overlay_colors::BOSS_BAR,
            legacy_font_color: None,
            show_percent: true,
            show_target: true,
            show_hp_value: true,
            show_hp_markers: true,
            show_shield: true,
            show_icons: false,
            icon_position: IconPosition::Bottom,
            legacy_font_scale: None,
            lower_bar_scale: 1.0,
            icon_scale: 1.0,
            legacy_visible_bosses: None,
            legacy_dynamic_background: None,
            clear_after_combat: true,
            show_border: true,
            border_color: default_overlay_border_color(),
            legacy_bar_gradient: None,
        }
    }
}
