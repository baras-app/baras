//! Class abilities with a cooldown of 30s or more, and consumables, generated
//! from assets/game-data/ability_data.csv and assets/game-data/off_gcd_extra.txt.

use super::base_ability_id;

include!(concat!(env!("OUT_DIR"), "/long_cooldown_abilities.rs"));

pub(crate) fn is_long_cooldown(ability_id: i64) -> bool {
    LONG_COOLDOWN_ABILITIES.contains(&ability_id) || LONG_COOLDOWN_ABILITIES.contains(&base_ability_id(ability_id))
}
