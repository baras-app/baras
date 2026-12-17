//! Example effects drawn in move mode

use super::EffectEntry;
use crate::overlays::samples::{SAMPLE_COLOR, SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_effects(n: usize) -> Vec<EffectEntry> {
    const STACKS: [u8; 3] = [3, 1, 2];
    const REMAINING: [f32; 3] = [12.3, 45.0, 8.5];
    (0..n)
        .map(|i| EffectEntry {
            effect_id: SAMPLE_ICON_ID - i as u64,
            icon_ability_id: SAMPLE_ICON_ID,
            name: format!("Effect {}", i + 1),
            display_text: String::new(),
            remaining_secs: REMAINING[i % REMAINING.len()],
            total_secs: 60.0,
            color: SAMPLE_COLOR,
            stacks: STACKS[i % STACKS.len()],
            stack_in_text: false,
            source_name: "Source".into(),
            target_name: "Target".into(),
            icon: Some(sample_icon()),
            show_icon: true,
            display_source: true,
            show_target: true,
            max_total_secs: None,
            max_remaining_secs: None,
            inactive: false,
            stack_priority: false,
            show_countdown: true,
        })
        .collect()
}
