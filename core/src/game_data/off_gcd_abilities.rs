//! Off-GCD ability IDs, generated from assets/game-data/ability_data.csv (no GCD in the game data)
//! plus assets/game-data/off_gcd_extra.txt.

use super::base_ability_id;

include!(concat!(env!("OUT_DIR"), "/off_gcd_abilities.rs"));
include!(concat!(env!("OUT_DIR"), "/conditional_off_gcd.rs"));

pub(crate) fn is_off_gcd(ability_id: i64) -> bool {
    OFF_GCD_ABILITIES.contains(&ability_id) || OFF_GCD_ABILITIES.contains(&base_ability_id(ability_id))
}

/// On-GCD unless a gear piece makes it off-GCD (assets/game-data/conditional_off_gcd.txt)
pub(crate) fn is_conditional_off_gcd(ability_id: i64) -> bool {
    CONDITIONAL_OFF_GCD.contains(&ability_id) || CONDITIONAL_OFF_GCD.contains(&base_ability_id(ability_id))
}
