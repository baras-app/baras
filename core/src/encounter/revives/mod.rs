//! Revive classification for the local player: battle rez (combat continues),
//! medcenter revive, or out-of-combat revive (both end the pull for them)

mod events;

use chrono::NaiveDateTime;

pub(crate) use events::{is_medcenter_revive, local_player_revived, record_medcenter_revive, track_battle_rez};

#[derive(Debug, Clone, Default)]
pub struct ReviveTracker {
    /// When the local player received RECENTLY_REVIVED (medcenter/probe revive).
    /// Starts the soft-timeout wipe detection for boss encounters
    pub immunity_time: Option<NaiveDateTime>,
    /// Casters with a battle rez pending on the local player (activated, not yet
    /// interrupted/canceled). Per caster: overlapping rezzes are routine, and the
    /// game cancels the later cast while the earlier one still lands.
    pub battle_rez_casters: Vec<i64>,
    /// Local player revived out of combat (no battle rez): ends combat
    pub ooc_revive_time: Option<NaiveDateTime>,
}
