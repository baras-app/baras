mod events;

use chrono::NaiveDateTime;

pub(crate) use events::{is_medcenter_revive, local_player_revived, record_medcenter_revive, track_battle_rez};

#[derive(Debug, Clone, Default)]
pub struct ReviveTracker {
    /// RECENTLY_REVIVED (medcenter/probe revive); starts the soft-timeout wipe detection for boss encounters
    pub immunity_time: Option<NaiveDateTime>,
    /// Activated, not yet interrupted/canceled. Per caster: overlapping rezzes are routine, and the game cancels the
    /// later cast while the earlier one still lands.
    pub battle_rez_casters: Vec<i64>,
    /// No battle rez: ends combat
    pub ooc_revive_time: Option<NaiveDateTime>,
}
