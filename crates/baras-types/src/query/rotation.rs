use serde::{Deserialize, Serialize};

use super::ChannelPress;

// ─────────────────────────────────────────────────────────────────────────────
// Rotation Analysis Types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationEvent {
    pub time_secs: f32,
    pub ability_id: i64,
    pub ability_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GcdSlot {
    pub gcd_ability: RotationEvent,
    pub off_gcd: Vec<RotationEvent>,
    /// None for the first slot
    pub gcd_gap: Option<f32>,
    /// Within `gcd_gap`: the raid dealt no damage or the player was dead
    #[serde(default)]
    pub gap_downtime_secs: f32,
    #[serde(default)]
    pub channel: Option<ChannelPress>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationCycle {
    pub slots: Vec<GcdSlot>,
    pub duration_secs: f32,
    pub total_damage: f64,
    pub effective_heal: f64,
    pub crit_count: i64,
    pub hit_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RotationAnalysis {
    pub cycles: Vec<RotationCycle>,
    pub abilities: Vec<(i64, String)>,
    /// In-combat presses only
    #[serde(default)]
    pub summary: GcdSummary,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GcdSummary {
    pub gcd_count: u32,
    /// Lowest spike of gaps after instant on-GCD presses
    pub expected_gcd_secs: f32,
    pub median_gap_secs: f32,
    /// Gaps longer than their press takes, past the margin
    pub long_gaps: u32,
    /// Beyond what their press takes, downtime excluded
    pub lost_secs: f32,
    /// While the rest of the raid dealt no damage or the player was dead
    #[serde(default)]
    pub downtime_secs: f32,
    pub channels_full: u32,
    pub channels_clipped: u32,
    pub channels_interrupted: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityUsageRow {
    pub ability_name: String,
    pub ability_id: i64,
    pub cast_count: i64,
    pub first_cast_secs: f32,
    pub last_cast_secs: f32,
    /// 0.0 if < 2 casts
    pub avg_time_between: f32,
    /// 0.0 if < 2 casts
    pub median_time_between: f32,
    /// 0.0 if < 2 casts
    pub min_time_between: f32,
    /// 0.0 if < 2 casts
    pub max_time_between: f32,
    pub timestamps: Vec<f32>,
    #[serde(default)]
    pub is_defensive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseSegment {
    pub phase_id: String,
    pub phase_name: String,
    pub instance: i64,
    pub start_secs: f32,
    pub end_secs: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncounterTimeline {
    pub duration_secs: f32,
    pub phases: Vec<PhaseSegment>,
}

/// Seconds from combat start
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: f32,
    pub end: f32,
}

impl TimeRange {
    pub fn new(start: f32, end: f32) -> Self {
        Self { start, end }
    }

    pub fn full(duration: f32) -> Self {
        Self {
            start: 0.0,
            end: duration,
        }
    }

    pub fn is_full(&self, duration: f32) -> bool {
        self.start <= 0.01 && (self.end - duration).abs() < 0.01
    }

    pub fn sql_filter(&self) -> String {
        format!(
            "combat_time_secs >= {} AND combat_time_secs <= {}",
            self.start, self.end
        )
    }
}
