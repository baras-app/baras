//! Example casts drawn in move mode

use std::collections::VecDeque;
use std::time::Instant;

use super::AbilityCastEntry;
use crate::overlays::samples::{SAMPLE_ICON_ID, sample_icon};

pub(super) fn sample_casts(n: usize) -> VecDeque<AbilityCastEntry> {
    (0..n)
        .map(|i| AbilityCastEntry {
            ability_id: SAMPLE_ICON_ID,
            name: format!("Ability {}", i + 1),
            cast_at: Instant::now(),
            icon: Some(sample_icon()),
        })
        .collect()
}
