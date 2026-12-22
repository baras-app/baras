use serde::{Deserialize, Serialize};

use super::{ChannelPress, RatingSource};

/// Next press this far past the time its ability takes = long
pub const LONG_GCD_MARGIN_SECS: f32 = 0.2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GcdPress {
    pub time_secs: f32,
    pub interval_secs: f32,
    pub ability: String,
    pub ability_id: i64,
    pub next: String,
    pub next_id: i64,
    /// The expected GCD, its scaled cast time, or for a channel the full channel at this press's tick rate
    pub expected_secs: f32,
    pub channel: Option<ChannelPress>,
}

impl GcdPress {
    pub fn is_long(&self) -> bool {
        is_long_gap(self.interval_secs, self.expected_secs)
    }

    pub fn is_clipped(&self) -> bool {
        self.channel.is_some_and(|c| c.is_cut())
    }
}

pub fn is_long_gap(interval_secs: f32, expected_secs: f32) -> bool {
    interval_secs >= expected_secs + LONG_GCD_MARGIN_SECS
}

/// 0 when empty; the lower of the two middle values for an even count's median
pub fn quantile(sorted: &[f32], q: f32) -> f32 {
    let last = sorted.len().saturating_sub(1);
    sorted.get((last as f32 * q) as usize).copied().unwrap_or(0.0)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityInterval {
    pub ability_id: i64,
    pub ability_name: String,
    pub uses: u32,
    pub median_secs: f32,
    pub longest_secs: f32,
    pub expected_secs: f32,
}

/// Channels are judged against their game-data tick count
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GcdAnalysis {
    pub gcd_count: u32,
    /// The detected GCD, not the median of `intervals_secs`
    pub typical_gcd_secs: f32,
    /// Ascending
    pub intervals_secs: Vec<f32>,
    /// Every press but the last
    pub presses: Vec<GcdPress>,
    /// Most used first
    pub abilities: Vec<AbilityInterval>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DummyPercentiles {
    pub dps: u8,
    pub crit: u8,
    pub crit_damage: u8,
    pub apm: u8,
    pub ttk: u8,
    /// Parses the discipline's percentiles are drawn from (mirror included)
    pub count: u32,
    pub source: RatingSource,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DummyParse {
    pub dps: i64,
    pub apm: f32,
    /// 0-100
    pub crit_pct: f32,
    /// 0-100
    pub crit_damage_pct: f32,
    pub duration_secs: f32,
    pub killed: bool,
    /// None when not a kill or the rating table couldn't be had
    pub percentiles: Option<DummyPercentiles>,
    pub gcd: GcdAnalysis,
}
