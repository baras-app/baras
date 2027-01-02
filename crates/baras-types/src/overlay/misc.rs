use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Notes Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NotesOverlayConfig {
    /// Pre-Scale size in px: read once by `migrate_own_text_sizes`
    #[serde(default, skip_serializing, rename = "font_size")]
    pub legacy_font_size: Option<u8>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
}

/// Notes text at 100% Scale
pub const NOTES_BASE_FONT_SIZE: f32 = 14.0;

// ─────────────────────────────────────────────────────────────────────────────
// Combat Time Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatTimeOverlayConfig {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default = "default_true")]
    pub clear_after_combat: bool,
}

impl Default for CombatTimeOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            legacy_dynamic_background: None,
            clear_after_combat: true,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Ability Cast Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityCastOverlayConfig {
    #[serde(default = "default_ability_cast_prune_secs")]
    pub prune_secs: f32,
    #[serde(default, skip_serializing, rename = "icon_size")]
    pub legacy_icon_size: Option<u8>,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    /// Newest cast lowest
    #[serde(default)]
    pub stack_from_bottom: bool,
}

fn default_ability_cast_prune_secs() -> f32 {
    10.0
}
/// At 100% scale
pub const ABILITY_CAST_ICON_SIZE: f32 = 24.0;

impl Default for AbilityCastOverlayConfig {
    fn default() -> Self {
        Self {
            prune_secs: default_ability_cast_prune_secs(),
            legacy_icon_size: None,
            legacy_font_scale: None,
            legacy_font_color: None,
            legacy_dynamic_background: None,
            stack_from_bottom: false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Operation Timer Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationTimerOverlayConfig {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
}

impl Default for OperationTimerOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            legacy_dynamic_background: None,
        }
    }
}
