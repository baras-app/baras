//! What the service sends to the boss priority overlay

use std::sync::Arc;

/// Rows the cast bar ends within this of count as ready for the pick
pub(super) const PICK_EPS: f32 = 0.05;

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

impl BossPriorityData {
    /// Progress toward the next major cast, 0 to 1
    pub(super) fn progress(&self) -> f32 {
        let Some(next_in) = self.next_in else { return 0.0 };
        let total = self.since_cast + next_in.max(0.0);
        if total > 0.0 { self.since_cast / total } else { 1.0 }
    }

    /// What the boss casts next: the highest priority ready when the hold ends, or later when every
    /// ready ability is behind a lockout window or still cooling down. Several = a random pick.
    /// Only changes when the boss casts
    pub(super) fn next_rows(&self) -> Vec<&BossPriorityRow> {
        let Some(soonest) = self.rows.iter().filter_map(|r| r.free_in).reduce(f32::min) else {
            return Vec::new();
        };
        let pick_in = soonest.max(self.hold_in) + PICK_EPS;
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.free_in.is_some_and(|secs| secs <= pick_in))
            .collect();
        if let Some(highest) = rows.iter().map(|r| r.prio).max() {
            rows.retain(|r| r.prio == highest);
        }
        rows
    }
}
