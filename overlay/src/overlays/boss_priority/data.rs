//! What the service sends to the boss priority overlay

use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct BossPriorityAbility {
    pub name: String,
    pub icon_ability_id: u64,
    /// The boss timer's color for it; the default fill without one
    pub color: Option<[u8; 4]>,
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

#[derive(Debug, Clone)]
pub struct BossPriorityRow {
    pub ability: BossPriorityAbility,
    pub prio: i32,
    /// Seconds until off cooldown (0 = ready), fixed at its cast; None = not usable in this phase
    pub ready_in: Option<f32>,
    /// Seconds until the boss could pick it: also after a lockout window
    pub free_in: Option<f32>,
    /// Length of the cooldown in progress, for the fill
    pub cooldown_secs: f32,
}

#[derive(Debug, Clone, Default)]
pub struct BossPriorityData {
    /// Seconds since the boss's last major cast started (or since the pull, before its first)
    pub since_cast: f32,
    /// Seconds until that cast's hold ends (0 = over)
    pub hold_in: f32,
    /// The countdown to the next major cast, its zero fixed when the boss started its cast: a late cast
    /// holds it at "Due", it never jumps. None = nothing coming in this phase
    pub next_in: Option<f32>,
    /// Seconds since the boss's current cast was canceled (the countdown restarted then)
    pub canceled_ago: Option<f32>,
    /// Highest priority first
    pub rows: Vec<BossPriorityRow>,
}
