use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Notes Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotesOverlayConfig {
    #[serde(default = "default_notes_font_size")]
    pub font_size: u8,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default)]
    pub dynamic_background: bool,
}

fn default_notes_font_size() -> u8 {
    14
}

impl Default for NotesOverlayConfig {
    fn default() -> Self {
        Self {
            font_size: default_notes_font_size(),
            legacy_font_color: None,
            dynamic_background: false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Combat Time Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatTimeOverlayConfig {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default)]
    pub dynamic_background: bool,
    #[serde(default = "default_true")]
    pub clear_after_combat: bool,
}

impl Default for CombatTimeOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            dynamic_background: false,
            clear_after_combat: true,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Ability Cast Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityCastOverlayConfig {
    #[serde(default = "default_ability_cast_prune_secs")]
    pub prune_secs: f32,
    #[serde(default, skip_serializing, rename = "icon_size")]
    pub legacy_icon_size: Option<u8>,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default)]
    pub dynamic_background: bool,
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
            dynamic_background: false,
            stack_from_bottom: false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Operation Timer Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationTimerOverlayConfig {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default)]
    pub dynamic_background: bool,
}

impl Default for OperationTimerOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            dynamic_background: false,
        }
    }
}
