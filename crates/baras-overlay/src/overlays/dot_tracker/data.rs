use crate::icons::IconData;
use crate::utils::share_of;

#[derive(Debug, Clone)]
pub struct DotEntry {
    pub effect_id: u64,
    pub icon_ability_id: u64,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    /// Fallback if no icon
    pub color: [u8; 4],
    pub source_name: String,
    pub target_name: String,
    pub icon: Option<IconData>,
    /// False = colored square
    pub show_icon: bool,
}

impl DotEntry {
    /// 0.0 (expired) to 1.0 (full)
    pub(crate) fn progress(&self) -> f32 {
        share_of(self.remaining_secs, self.total_secs).unwrap_or(1.0)
    }

    /// Empty without an end
    pub(crate) fn format_time(&self, european: bool) -> String {
        if self.total_secs <= 0.0 {
            return String::new();
        }
        baras_types::formatting::format_countdown_compact(self.remaining_secs, "0", european)
    }
}

#[derive(Debug, Clone)]
pub struct DotTarget {
    pub entity_id: i64,
    pub name: String,
    pub dots: Vec<DotEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct DotTrackerData {
    pub targets: Vec<DotTarget>,
}
