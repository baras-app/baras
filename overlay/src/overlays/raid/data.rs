//! What the service sends to the raid overlay

use std::time::Instant;

use tiny_skia::Color;

use crate::icons::IconData;
use crate::utils::color_from_rgba;

/// Player role for icon display
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerRole {
    #[default]
    Dps,
    Tank,
    Healer,
}

impl PlayerRole {
    /// Role icon file; damage dealers have none
    pub(super) fn icon_name(self) -> Option<&'static str> {
        match self {
            Self::Dps => None,
            Self::Tank => Some("icon_tank"),
            Self::Healer => Some("icon_heal"),
        }
    }
}

/// A tracked effect on a player (buff, debuff, HoT, etc.)
#[derive(Debug, Clone)]
pub struct RaidEffect {
    /// Unique ID for this effect instance
    pub effect_id: u64,
    /// Display name of the effect
    pub name: String,
    /// Number of stacks/charges (0 = no stacking display)
    pub charges: u8,
    /// Show the charge count even at 1 (default hides counts below 2)
    pub show_single_stack: bool,
    /// When this effect expires (None = permanent until removed)
    pub expires_at: Option<Instant>,
    /// Total duration of the effect (for fill percentage calculation)
    pub duration: Option<std::time::Duration>,
    /// Color for the effect indicator
    pub color: Color,
    pub icon_ability_id: u64,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<IconData>,
    /// Per-effect icon toggle from the effect definition; combined with the
    /// overlay-level `show_effect_icons` config (both must be true to render an icon)
    pub show_icon: bool,
}

impl RaidEffect {
    pub fn new(effect_id: u64, name: impl Into<String>) -> Self {
        Self {
            effect_id,
            name: name.into(),
            charges: 0,
            show_single_stack: false,
            expires_at: None,
            duration: None,
            color: Color::from_rgba8(100, 180, 255, 255),
            icon_ability_id: 0,
            icon: None,
            show_icon: true,
        }
    }

    pub fn with_show_single_stack(mut self, show: bool) -> Self {
        self.show_single_stack = show;
        self
    }

    pub fn with_charges(mut self, charges: u8) -> Self {
        self.charges = charges;
        self
    }

    pub fn with_expiry(mut self, expires_at: Instant) -> Self {
        self.expires_at = Some(expires_at);
        self
    }

    /// Set the effect duration (used for fill percentage calculation)
    pub fn with_duration(mut self, duration: std::time::Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Set color from RGBA u8 array (convenience for external code)
    pub fn with_color_rgba(mut self, rgba: [u8; 4]) -> Self {
        self.color = color_from_rgba(rgba);
        self
    }

    /// Set the ability whose icon to show, and its picture
    pub fn with_icon(mut self, ability_id: u64, icon: IconData) -> Self {
        self.icon_ability_id = ability_id;
        self.icon = Some(icon);
        self
    }

    /// Set the per-effect icon toggle
    pub fn with_show_icon(mut self, show_icon: bool) -> Self {
        self.show_icon = show_icon;
        self
    }

    /// Check if the effect has expired
    pub(crate) fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|exp| exp <= Instant::now())
    }

    /// Calculate the fill percentage (0.0 = expired, 1.0 = full duration remaining)
    /// Returns 1.0 if no duration/expiry is set (permanent effect)
    pub(crate) fn fill_percent(&self) -> f32 {
        match (self.expires_at, self.duration) {
            (Some(expires), Some(duration)) => {
                let now = Instant::now();
                if now >= expires {
                    0.0
                } else {
                    let remaining = expires.duration_since(now);
                    (remaining.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
                }
            }
            _ => 1.0, // Permanent effect or no duration info
        }
    }
}

/// A single player frame in the raid display
#[derive(Debug, Clone)]
pub struct RaidFrame {
    /// Visual slot position (0-15 for a 16-player raid)
    pub slot: u8,
    /// Player entity ID (None if slot is empty)
    pub player_id: Option<i64>,
    /// Player display name
    pub name: String,
    /// Current HP percentage (0.0 - 1.0)
    pub hp_percent: f32,
    /// Player's role
    pub role: PlayerRole,
    /// Class icon filename (e.g., "assassin.png") for class icon display
    pub class_icon: Option<String>,
    /// Active effects on this player
    pub effects: Vec<RaidEffect>,
    /// Is this the local player?
    pub is_self: bool,
    /// The reading fitted two or more players equally well. Pulses in
    /// rearrange mode so the user can see which frames to sort out.
    pub ambiguous: bool,
}

impl RaidFrame {
    /// Create an empty frame at the given slot
    pub fn empty(slot: u8) -> Self {
        Self {
            slot,
            player_id: None,
            name: String::new(),
            hp_percent: 0.0,
            role: PlayerRole::Dps,
            class_icon: None,
            effects: Vec::new(),
            is_self: false,
            ambiguous: false,
        }
    }

    /// A provisional OCR label still counts as an occupied frame.
    pub fn is_empty(&self) -> bool {
        self.name.is_empty()
    }

    /// Clear the frame (remove player)
    pub fn clear(&mut self) {
        self.player_id = None;
        self.name.clear();
        self.hp_percent = 0.0;
        self.role = PlayerRole::Dps;
        self.class_icon = None;
        self.effects.clear();
        self.is_self = false;
        self.ambiguous = false;
    }

    /// Remove all expired effects
    pub(crate) fn prune_expired_effects(&mut self) {
        self.effects.retain(|e| !e.is_expired());
    }
}

/// Data update for the raid overlay
#[derive(Debug, Clone)]
pub struct RaidFrameData {
    pub frames: Vec<RaidFrame>,
}
