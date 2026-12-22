use super::TimerEntry;
use baras_types::LeadIn;

use crate::overlays::samples::{SAMPLE_COLOR, SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_timers(n: usize, lead_in: LeadIn) -> Vec<TimerEntry> {
    const LEFT: [f32; 3] = [0.75, 0.4, 0.1];
    let total_secs = match lead_in {
        LeadIn::Within(secs) => f32::from(secs),
        _ => 60.0,
    };
    (0..n)
        .map(|i| TimerEntry {
            key: i as u64,
            name: format!("Timer {}", i + 1),
            remaining_secs: total_secs * LEFT[i % LEFT.len()],
            total_secs,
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
