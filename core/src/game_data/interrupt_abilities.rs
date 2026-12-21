//! Interrupt ability IDs, generated from `assets/game-data/ability_data.csv` (`is_interrupt` and off the GCD),
//! and the cleanses, a list in `build.rs`.

include!(concat!(env!("OUT_DIR"), "/interrupt_abilities.rs"));
#[cfg(feature = "query")]
include!(concat!(env!("OUT_DIR"), "/cleanse_abilities.rs"));
