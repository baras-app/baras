//! Example targets drawn in move mode

use super::{DotEntry, DotTarget};
use crate::overlays::samples::{SAMPLE_COLOR, SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_targets(targets: usize, dots: usize) -> Vec<DotTarget> {
    const REMAINING: [f32; 4] = [12.3, 8.5, 45.0, 2.4];
    (0..targets)
        .map(|t| DotTarget {
            entity_id: -(t as i64) - 1,
            name: format!("Target {}", t + 1),
            dots: (0..dots)
                .map(|d| DotEntry {
                    effect_id: SAMPLE_ICON_ID - (t * dots + d) as u64,
                    icon_ability_id: SAMPLE_ICON_ID,
                    name: format!("DOT {}", d + 1),
                    remaining_secs: REMAINING[(t + d) % REMAINING.len()],
                    total_secs: 60.0,
                    color: SAMPLE_COLOR,
                    source_name: "Source".into(),
                    target_name: format!("Target {}", t + 1),
                    icon: Some(sample_icon()),
                    show_icon: true,
                })
                .collect(),
        })
        .collect()
}
