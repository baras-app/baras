//! Shared helpers for the move-mode sample entries that list overlays draw.

use std::sync::{Arc, OnceLock};

use crate::class_icons::Role;
use crate::icons::IconData;

/// Rows of `row` height with `gap` between them that fit `available`, in 1..=cap
pub(crate) fn rows_that_fit(available: f32, row: f32, gap: f32, cap: usize) -> usize {
    let fit = ((available + gap) / (row + gap)).floor().max(0.0) as usize;
    fit.clamp(1, cap.max(1))
}

/// (name, share of top value, class, discipline, role)
pub(crate) const SAMPLE_PLAYERS: [(&str, f32, &str, &str, Role); 8] = [
    ("Zas'kel", 1.00, "marauder", "annihilation", Role::Damage),
    ("Vharowyn", 0.92, "sniper", "virulence", Role::Damage),
    ("Ondorru", 0.84, "mercenary", "arsenal", Role::Damage),
    ("Xal-vyr", 0.76, "assassin", "hatred", Role::Damage),
    ("Miralei", 0.67, "sorcerer", "lightning", Role::Damage),
    ("Teekay", 0.58, "operative", "medicine", Role::Healer),
    ("Serapha", 0.49, "sorcerer", "corruption", Role::Healer),
    ("Brontes'bane", 0.38, "juggernaut", "immortal", Role::Tank),
];

/// Bar and square color of sample entries
pub(crate) const SAMPLE_COLOR: [u8; 4] = [90, 140, 200, 255];

/// Ability id carried by sample entries; never a real cached icon
pub(crate) const SAMPLE_ICON_ID: u64 = u64::MAX;

/// Shared solid-color icon for sample entries, built once
pub(crate) fn sample_icon() -> IconData {
    static ICON: OnceLock<IconData> = OnceLock::new();
    ICON.get_or_init(|| {
        const SIZE: u32 = 16;
        let px = [80, 80, 80, 150];
        Arc::new((SIZE, SIZE, px.repeat((SIZE * SIZE) as usize)))
    })
    .clone()
}
