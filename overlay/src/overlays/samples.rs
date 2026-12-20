//! Shared helpers for the move-mode sample entries that list overlays draw.

use std::sync::{Arc, OnceLock};

use crate::class_icons::Role;
use crate::icons::IconData;

pub(crate) use baras_types::rows_that_fit;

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

/// Source/target label of sample entry `i`, cycling through none, source,
/// target and both so move mode shows every look: (source, target,
/// display_source, show_target)
pub(crate) fn sample_entity(i: usize) -> (String, String, bool, bool) {
    let name = |offset: usize| SAMPLE_PLAYERS[(i + offset) % SAMPLE_PLAYERS.len()].0.to_string();
    (name(0), name(1), matches!(i % 4, 1 | 3), matches!(i % 4, 2 | 3))
}
