//! Release order of operations and lairs. Their names and kinds come from the encounter
//! definitions; release order is the one thing the definitions don't carry.

static RELEASE_ORDER: &[i64] = &[
    833571547775670,  // Eternity Vault
    833571547775669,  // Karagga's Palace
    833571547775688,  // Explosive Conflict
    137438992720,     // Terror From Beyond
    137438993037,     // Scum and Villainy
    137438993402,     // The Dread Fortress
    137438993410,     // The Dread Palace
    3367421863788544, // The Ravagers
    3367426158755840, // Temple of Sacrifice
    833571547775765,  // The Gods from the Machine
    833571547775792,  // Dxun
    833571547775799,  // R-4 Anomaly
    945872057669684,  // Children of Nul
    137438993300,     // Xeno
    137438993438,     // Eyeless
    137438993312,     // Toborro's Courtyard
    945872057669593,  // Queen's Hive
    3541801830973440, // Colossal Monolith
    945872057669657,  // Propagator Core
];

/// Release order of an operation or lair (its index in `RELEASE_ORDER`)
pub(crate) fn release_rank(area_id: i64) -> Option<usize> {
    RELEASE_ORDER.iter().position(|id| *id == area_id)
}
