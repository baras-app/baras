use std::sync::Arc;

use baras_engine::encounter::metrics::PlayerMetrics;
use tiny_skia::Color;

use crate::widgets::colors;

#[derive(Debug, Clone)]
pub struct MetricEntry {
    pub name: String,
    pub value: i64,
    pub max_value: i64,
    pub total_value: i64,
    pub color: Color,
    /// Primary portion of value, for split bars
    pub split_value: Option<i64>,
    /// Primary portion of total, for split bars
    pub total_split_value: Option<i64>,
    pub split_color: Option<Color>,
    pub class_icon: Option<String>,
    pub role: Option<crate::class_icons::Role>,
    /// Shown instead of the class icon when set
    pub discipline_icon: Option<String>,
    pub class_name: Option<String>,
    pub is_local: bool,
    /// PvP; sorted below friendlies
    pub is_enemy: bool,
    /// Overrides format_compact when set
    pub display_value: Option<String>,
    pub display_total: Option<String>,
    /// The player's full stats, for template placeholders beyond rate/total
    pub player: Option<Arc<PlayerMetrics>>,
}

#[derive(Debug, Clone, Default)]
pub struct MetricData {
    pub entries: Vec<MetricEntry>,
    /// Set during warzones, where cumulative totals are noise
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

    pub fn with_total(mut self, total: i64) -> Self {
        self.total_value = total;
        self
    }

    pub fn with_display(mut self, value: String, total: String) -> Self {
        self.display_value = Some(value);
        self.display_total = Some(total);
        self
    }

    pub fn with_split(mut self, split_rate: i64, split_total: i64) -> Self {
        self.split_value = Some(split_rate);
        self.total_split_value = Some(split_total);
        self
    }

    pub fn with_split_color(mut self, color: Color) -> Self {
        self.split_color = Some(color);
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_icon(mut self, icon: String) -> Self {
        self.class_icon = Some(icon);
        self
    }

    pub fn with_class_icon(mut self, icon: String, role: crate::class_icons::Role) -> Self {
        self.class_icon = Some(icon);
        self.role = Some(role);
        self
    }

    pub fn with_discipline_icon(mut self, icon: String) -> Self {
        self.discipline_icon = Some(icon);
        self
    }

    pub fn with_class_name(mut self, name: String) -> Self {
        self.class_name = Some(name);
        self
    }
}
