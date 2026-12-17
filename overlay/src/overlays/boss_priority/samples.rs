//! Example boss priorities drawn in move mode

use super::{BossPriorityAbility, BossPriorityData, BossPriorityRow};
use crate::overlays::samples::{SAMPLE_ICON_ID, sample_icon};

/// The move-mode preview: a coin flip coming up between two ready abilities
pub(super) fn sample() -> BossPriorityData {
    let row = |name: &str, prio: i32, ready_in: f32, cooldown_secs: f32| BossPriorityRow {
        ability: BossPriorityAbility {
            name: name.to_string(),
            icon_ability_id: SAMPLE_ICON_ID,
            color: None,
            icon: Some(sample_icon()),
        },
        prio,
        ready_in: Some(ready_in),
        free_in: Some(ready_in),
        cooldown_secs,
    };
    BossPriorityData {
        since_cast: 1.5,
        hold_in: 2.0,
        next_in: Some(2.0),
        canceled_ago: None,
        rows: vec![
            row("Lethal Strike", 50, 14.0, 30.0),
            row("Prepare for Harvest", 30, 6.0, 17.5),
            row("Acidic Rocketry", 20, 0.0, 20.0),
            row("Extraneous Expulsion", 20, 9.0, 25.0),
            row("Hungering Bite", 20, 0.0, 22.5),
            row("Prey Seeker", 20, 31.0, 45.0),
        ],
    }
}
