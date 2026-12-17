//! Example cooldowns drawn in move mode

use super::CooldownEntry;
use crate::overlays::samples::{SAMPLE_COLOR, SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_cooldowns(n: usize) -> Vec<CooldownEntry> {
    const CHARGES: [u8; 3] = [2, 1, 0];
    const REMAINING: [f32; 3] = [12.3, 45.0, 90.0];
    (0..n)
        .map(|i| CooldownEntry {
            ability_id: SAMPLE_ICON_ID - i as u64,
            name: format!("Ability {}", i + 1),
            remaining_secs: REMAINING[i % REMAINING.len()],
            total_secs: 120.0,
            icon_ability_id: SAMPLE_ICON_ID,
            charges: CHARGES[i % CHARGES.len()],
            max_charges: 2,
            color: SAMPLE_COLOR,
            source_name: "Source".into(),
            target_name: "Target".into(),
            icon: Some(sample_icon()),
            show_icon: true,
            display_source: true,
            show_target: true,
            is_in_ready_state: false,
        })
        .collect()
}
