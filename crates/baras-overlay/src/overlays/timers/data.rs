use crate::icons::IconData;
use crate::utils::share_of;

#[derive(Debug, Clone)]
pub struct TimerEntry {
    /// Stable per running bar (definition and target), across data updates
    pub key: u64,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    pub icon: Option<IconData>,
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
    pub(crate) fn progress(&self) -> f32 {
        self.share(self.remaining_secs)
    }

    /// A bar with a window counts to an approximate time: its countdown reads "~"
    pub(crate) fn is_approximate(&self) -> bool {
        self.window_secs > 0.0
    }

    pub(crate) fn window_fraction(&self) -> f32 {
        self.share(self.window_secs)
    }

    /// One boss GCD as a share of the bar (a window cell)
    pub(crate) fn gcd_fraction(&self) -> f32 {
        self.share(baras_types::BOSS_GCD_SECS)
    }

    fn share(&self, secs: f32) -> f32 {
        share_of(secs, self.total_secs).unwrap_or(0.0)
    }

    pub(crate) fn format_time(&self, european: bool) -> String {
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

#[derive(Debug, Clone, Default)]
pub struct TimerData {
    pub entries: Vec<TimerEntry>,
}
