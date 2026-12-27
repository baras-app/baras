//! Names for abilities and effects the game shows none for (boss mechanics,
//! hidden helpers), generated from the internal names in assets/game-data/ability_data.csv
//! and assets/game-data/effect_data.csv.

use super::base_ability_id;

include!(concat!(env!("OUT_DIR"), "/internal_names.rs"));

/// A readable name, in brackets, for an ability or effect the log writes without one
pub fn internal_name(id: i64) -> Option<&'static str> {
    INTERNAL_NAMES
        .get(&id)
        .or_else(|| INTERNAL_NAMES.get(&base_ability_id(id)))
        .copied()
}

include!(concat!(env!("OUT_DIR"), "/model_ability_names.rs"));

/// The game's name for an ability in a bundled boss model, or for one or an effect in a bundled encounter
pub fn model_ability_name(id: i64) -> Option<&'static str> {
    MODEL_ABILITY_NAMES.get(&id).copied()
}
