//! Notes, combat time, ability cast and operation timer overlays

use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Notes Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the encounter notes overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotesOverlayConfig {
    /// Font size for notes text (default 14)
    #[serde(default = "default_notes_font_size")]
    pub font_size: u8,
    /// Font color for notes text
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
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

/// Configuration for the standalone combat time overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatTimeOverlayConfig {
    /// Whether to show the "Combat Time" title and separator
    #[serde(default = "default_true")]
    pub show_title: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// Font color (RGBA)
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// When true, background shrinks to fit content
    #[serde(default)]
    pub dynamic_background: bool,
    /// When true, overlay clears when combat ends; otherwise keeps last time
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

/// Configuration for the recently-cast abilities overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityCastOverlayConfig {
    /// Maximum number of casts to display
    #[serde(default = "default_ability_cast_max_display")]
    pub max_display: u8,
    /// Seconds after which a cast is removed from the list
    #[serde(default = "default_ability_cast_prune_secs")]
    pub prune_secs: f32,
    /// Icon edge size in pixels (16 - 128)
    #[serde(default = "default_ability_cast_icon_size")]
    pub icon_size: u8,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// Font color (RGBA)
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// When true, background shrinks to fit content
    #[serde(default)]
    pub dynamic_background: bool,
    /// When true, rows anchor to the bottom edge with the newest cast lowest
    #[serde(default)]
    pub stack_from_bottom: bool,
}

fn default_ability_cast_max_display() -> u8 {
    8
}
fn default_ability_cast_prune_secs() -> f32 {
    10.0
}
fn default_ability_cast_icon_size() -> u8 {
    24
}

impl Default for AbilityCastOverlayConfig {
    fn default() -> Self {
        Self {
            max_display: default_ability_cast_max_display(),
            prune_secs: default_ability_cast_prune_secs(),
            icon_size: default_ability_cast_icon_size(),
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

/// Configuration for the operation timer overlay (persistent timer across encounters)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationTimerOverlayConfig {
    /// Whether to show the title (operation name or "Op Timer") and separator
    #[serde(default = "default_true")]
    pub show_title: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// Font color (RGBA)
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// When true, background shrinks to fit content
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
