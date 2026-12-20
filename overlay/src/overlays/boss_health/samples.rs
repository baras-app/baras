//! Example bosses drawn in move mode

use baras_core::game_data::Role;

use super::entry::{BossEntry, EntryIcons, Shield};

/// (name, fill, HP text, percent text)
const SAMPLE_BOSSES: [(&str, f32, &str, &str); 7] = [
    ("Dread Master Calphayus", 0.72, "7.1M", "72.0%"),
    ("Dread Master Raptus", 0.45, "4.4M", "45.0%"),
    ("Dread Master Bestia", 0.88, "8.7M", "88.0%"),
    ("Dread Master Tyrans", 0.31, "3.1M", "31.0%"),
    ("Dread Master Styrak", 0.64, "6.3M", "64.0%"),
    ("Dread Guard", 0.52, "5.1M", "52.0%"),
    ("Kephess the Undying", 0.19, "1.9M", "19.0%"),
];

/// Bosses with every part filled in
pub(super) fn sample_entries(count: usize) -> Vec<BossEntry<'static>> {
    SAMPLE_BOSSES
        .iter()
        .cycle()
        .take(count)
        .map(|&(name, progress, health, percent)| BossEntry {
            name,
            progress,
            health: health.to_string(),
            percent: percent.to_string(),
            marker: Some((50.0, "Burn")),
            shield: Some(Shield {
                progress: 0.6,
                amount: "150.00K".to_string(),
                icon: None,
            }),
            target: Some(("Tank", Some(Role::Tank))),
            icons: EntryIcons::Placeholders,
        })
        .collect()
}
