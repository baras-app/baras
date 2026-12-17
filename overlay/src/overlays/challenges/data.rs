//! What the service sends to the challenges overlay

use std::collections::HashMap;

use baras_core::context::ChallengeColumns;
use tiny_skia::Color;

use crate::class_icons::Role;

/// Data for the challenges overlay
#[derive(Debug, Clone, Default)]
pub struct ChallengeData {
    /// Challenge entries to display
    pub entries: Vec<ChallengeEntry>,
    /// Boss encounter name (for header)
    pub boss_name: Option<String>,
    /// Total encounter duration in seconds
    pub duration_secs: f32,
    /// Phase durations (phase_id → seconds)
    pub phase_durations: HashMap<String, f32>,
}

/// Single challenge entry for display
#[derive(Debug, Clone)]
pub struct ChallengeEntry {
    /// Challenge display name
    pub name: String,
    /// Current total value
    pub value: i64,
    /// Number of events contributing
    pub event_count: u32,
    /// Value per second (if time-based)
    pub per_second: Option<f32>,
    /// Per-player breakdown (sorted by value descending)
    pub by_player: Vec<PlayerContribution>,
    /// Challenge duration in seconds (may differ from encounter duration for phase-specific)
    pub duration_secs: f32,
    /// Whether this challenge is enabled for display
    pub enabled: bool,
    /// Bar color for this challenge (optional, uses default if None)
    pub color: Option<Color>,
    /// Which columns to display for this challenge
    pub columns: ChallengeColumns,
    /// One window of a per-occurrence challenge; drawn in a lighter shade
    pub is_occurrence: bool,
}

impl Default for ChallengeEntry {
    fn default() -> Self {
        Self {
            name: String::new(),
            value: 0,
            event_count: 0,
            per_second: None,
            by_player: Vec::new(),
            duration_secs: 0.0,
            enabled: true,
            color: None,
            columns: ChallengeColumns::default(),
            is_occurrence: false,
        }
    }
}

/// A player's contribution to a challenge
#[derive(Debug, Clone)]
pub struct PlayerContribution {
    /// Player entity ID (for linking to encounter data)
    pub entity_id: i64,
    /// Player name (resolved from encounter)
    pub name: String,
    /// Player's value contribution
    pub value: i64,
    /// Percentage of total (0.0-100.0)
    pub percent: f32,
    /// Value per second (if applicable)
    pub per_second: Option<f32>,
    /// True for the local player — bolded in display, like metric overlays
    pub is_local: bool,
    /// Optional class icon name (e.g. "assassin"); rendered when icon_mode is Class
    pub class_icon: Option<String>,
    /// Optional discipline icon name (e.g. "lightning"); rendered when icon_mode is Discipline
    pub discipline_icon: Option<String>,
    /// Optional role for class-icon tinting (Tank/Healer/Damage)
    pub role: Option<Role>,
    /// Class name (e.g. "Sorcerer"), for class-colored bars
    pub class_name: Option<String>,
}
