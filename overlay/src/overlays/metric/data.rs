//! What the service sends to a metric overlay

use std::sync::Arc;

use baras_core::PlayerMetrics;
use tiny_skia::Color;

use crate::widgets::colors;

/// Entry in a DPS/HPS metric
#[derive(Debug, Clone)]
pub struct MetricEntry {
    pub name: String,
    /// Per-second rate (e.g., DPS, HPS)
    pub value: i64,
    /// Maximum value for progress bar scaling
    pub max_value: i64,
    /// Cumulative total (e.g., total damage dealt)
    pub total_value: i64,
    pub color: Color,
    /// Optional primary portion of value (for split bar rendering)
    pub split_value: Option<i64>,
    /// Optional primary portion of total (for split bar rendering)
    pub total_split_value: Option<i64>,
    /// Optional custom color for secondary portion of split bar
    pub split_color: Option<Color>,
    /// Optional class icon name (e.g., "assassin", "guardian")
    pub class_icon: Option<String>,
    /// Optional role for icon tinting
    pub role: Option<crate::class_icons::Role>,
    /// Optional discipline icon name (e.g., "lightning.png"). Shown instead of class icon when set.
    pub discipline_icon: Option<String>,
    /// Optional class name for class-color bar rendering (e.g., "Sorcerer", "Sage")
    pub class_name: Option<String>,
    /// Whether this entry belongs to the local player
    pub is_local: bool,
    /// Whether this entry is an enemy player (PvP) — sorted below friendlies
    pub is_enemy: bool,
    /// Pre-formatted rate string (overrides format_compact when set)
    pub display_value: Option<String>,
    /// Pre-formatted total string (overrides format_compact when set)
    pub display_total: Option<String>,
    /// The player's full stats, for template placeholders beyond rate/total
    pub player: Option<Arc<PlayerMetrics>>,
}

/// Payload for a metric overlay data update
#[derive(Debug, Clone, Default)]
pub struct MetricData {
    pub entries: Vec<MetricEntry>,
    /// Suppress the totals column regardless of appearance config
    /// (set during warzones, where cumulative totals are noise)
    pub hide_totals: bool,
}

impl MetricEntry {
    pub fn new(name: impl Into<String>, value: i64, max_value: i64) -> Self {
        Self {
            name: name.into(),
            value,
            max_value,
            total_value: 0,
            color: colors::dps_bar_fill(),
            split_value: None,
            total_split_value: None,
            split_color: None,
            class_icon: None,
            role: None,
            discipline_icon: None,
            class_name: None,
            is_local: false,
            is_enemy: false,
            display_value: None,
            display_total: None,
            player: None,
        }
    }

    /// Set the cumulative total value
    pub fn with_total(mut self, total: i64) -> Self {
        self.total_value = total;
        self
    }

    pub fn with_display(mut self, value: String, total: String) -> Self {
        self.display_value = Some(value);
        self.display_total = Some(total);
        self
    }

    /// Set primary portion values for split bar rendering
    pub fn with_split(mut self, split_rate: i64, split_total: i64) -> Self {
        self.split_value = Some(split_rate);
        self.total_split_value = Some(split_total);
        self
    }

    /// Set custom color for secondary portion of split bar
    pub fn with_split_color(mut self, color: Color) -> Self {
        self.split_color = Some(color);
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Set class icon for display
    pub fn with_icon(mut self, icon: String) -> Self {
        self.class_icon = Some(icon);
        self
    }

    /// Set class icon and role for icon display
    pub fn with_class_icon(mut self, icon: String, role: crate::class_icons::Role) -> Self {
        self.class_icon = Some(icon);
        self.role = Some(role);
        self
    }

    /// Set the discipline-specific icon (e.g., "lightning.png"). Takes priority over class icon.
    pub fn with_discipline_icon(mut self, icon: String) -> Self {
        self.discipline_icon = Some(icon);
        self
    }

    /// Set the class name for class-color bar rendering.
    pub fn with_class_name(mut self, name: String) -> Self {
        self.class_name = Some(name);
        self
    }
}
