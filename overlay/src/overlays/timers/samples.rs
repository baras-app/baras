//! Example timers drawn in move mode

use super::TimerEntry;
use crate::overlays::samples::{SAMPLE_COLOR, SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_timers(n: usize) -> Vec<TimerEntry> {
    const REMAINING: [f32; 3] = [45.0, 24.0, 6.0];
    (0..n)
        .map(|i| TimerEntry {
            key: i as u64,
            name: format!("Timer {}", i + 1),
            remaining_secs: REMAINING[i % REMAINING.len()],
            total_secs: 60.0,
            color: SAMPLE_COLOR,
            icon_ability_id: Some(SAMPLE_ICON_ID),
            icon: Some(sample_icon()),
            upcoming: false,
            window_secs: 0.0,
            dropped: false,
            tie: 0,
        })
        .collect()
}
