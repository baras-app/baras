use std::collections::{HashMap, HashSet};

use chrono::NaiveDateTime;

use super::audio::block_cue::BlockCue;
use super::{ActiveTimer, TimerKey, TimerManager};
use crate::intern::IStr;

/// The timers of one fight: gone as a whole when it ends or the next one begins
#[derive(Debug, Default)]
pub(super) struct FightRun {
    /// None until the fight's first signal
    pub encounter_id: Option<u64>,

    /// Countdown timers with duration > 0
    pub active_timers: HashMap<TimerKey, ActiveTimer>,
    pub last_fired: HashMap<TimerKey, NaiveDateTime>,

    /// In first-cast order (numbers them for `{n}`)
    pub casters: Vec<(IStr, i64)>,

    /// Combat-time triggers (CombatStart / TimeElapsed) already started this combat; prevents re-creation after
    /// cancellation.
    pub combat_time_started: HashSet<String>,
    pub blocks: Vec<u8>,
    pub block_cues: Vec<BlockCue>,
}

impl TimerManager {
    /// The board stays readable until the next fight, and a countdown being spoken keeps its turn
    pub(super) fn end_run(&mut self) {
        self.run = FightRun::default();
        self.cues.clear();
        if let Some(reactive) = &mut self.reactive {
            reactive.reset();
        }
    }
}
