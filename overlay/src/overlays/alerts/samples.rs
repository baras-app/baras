//! Example alerts drawn in move mode

use super::AlertEntry;
use crate::overlays::samples::{SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_alerts(n: usize) -> Vec<AlertEntry> {
    const COLORS: [[u8; 4]; 3] = [[255, 80, 80, 255], [255, 210, 50, 255], [255, 255, 255, 255]];
    (0..n)
        .map(|i| AlertEntry {
            icon_ability_id: Some(SAMPLE_ICON_ID),
            icon: Some(sample_icon()),
            ..AlertEntry::new(format!("Alert {}", i + 1), COLORS[i % COLORS.len()], 3600.0)
        })
        .collect()
}
