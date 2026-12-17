//! What the service sends to the timer overlay

use std::sync::Arc;

/// A single timer entry for display
#[derive(Debug, Clone)]
pub struct TimerEntry {
    /// Stable per running bar (definition and target), across data updates
    pub key: u64,
    /// Timer display name
    pub name: String,
    /// Remaining time in seconds
    pub remaining_secs: f32,
    /// Total duration in seconds (for progress calculation)
    pub total_secs: f32,
    /// Bar color (RGBA)
    pub color: [u8; 4],
    /// Optional ability ID for icon display
    pub icon_ability_id: Option<u64>,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
    /// A model-driven bar that ran out while the boss has yet to cast: held at zero as "~0"
    pub upcoming: bool,
    /// Shaded "could land now" zone before the zero, in seconds (0 = none)
    pub window_secs: f32,
    /// Canceled: the slot shows an X for one GCD
    pub dropped: bool,
    /// Bars with the same nonzero id are equal-priority abilities ready for the same boss turn (a
    /// random pick decides): they stay together inside one outline, on one countdown
    pub tie: u8,
}

impl TimerEntry {
    /// Progress as 0.0 (expired) to 1.0 (full)
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 0.0;
        }
        (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// A bar with a window counts to an approximate time: its countdown reads "~"
    pub fn is_approximate(&self) -> bool {
        self.window_secs > 0.0
    }

    /// The shaded zone as a share of the bar
    pub fn window_fraction(&self) -> f32 {
        self.share(self.window_secs)
    }

    /// One boss GCD as a share of the bar (a window cell)
    pub fn gcd_fraction(&self) -> f32 {
        self.share(baras_types::BOSS_GCD_SECS)
    }

    fn share(&self, secs: f32) -> f32 {
        if self.total_secs <= 0.0 {
            return 0.0;
        }
        (secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// Format remaining time as MM:SS or S.s
    pub fn format_time(&self, european: bool) -> String {
        if self.dropped {
            return String::new();
        }
        if self.upcoming {
            return "~0".to_string();
        }
        let time = baras_types::formatting::format_countdown(self.remaining_secs, "", "0:00", european);
        match self.is_approximate() {
            true => format!("~{time}"),
            false => time,
        }
    }
}

/// Data sent from service to timer overlay
#[derive(Debug, Clone, Default)]
pub struct TimerData {
    /// Current active timers
    pub entries: Vec<TimerEntry>,
}
