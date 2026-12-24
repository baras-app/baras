//! Which server instance a visit belongs to, judged from NPC ids.
//! Shared by Raid Summaries (runs stitched across logs) and the live session
//! (encounter sections), so both draw the line in the same place.

use std::collections::BTreeSet;

use baras_types::history::InstanceVisit;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct InstanceLineage {
    pub prefix: i64,
    pub max_ctr: i64,
    pub trash: BTreeSet<i64>,
    pub bosses: BTreeSet<i64>,
    pub locked: bool,
}

impl InstanceLineage {
    pub(crate) fn continues(&self, v: &InstanceVisit, same_character: bool) -> bool {
        if v.prefix != self.prefix {
            return self.locked && same_character;
        }
        if v.min_ctr <= self.max_ctr || self.locked {
            return true;
        }
        // Everything is newer: a reset shows as a killed boss or trash dying
        // again. An operation only gets here before its first boss kill:
        // deeper in, its trash types repeat and some packs come back.
        !(v.bosses.iter().any(|c| self.bosses.contains(c)) || v.trash.iter().any(|c| self.trash.contains(c)))
    }

    /// Operations: a kill ties every later visit to the run. A 4-player run again is a new instance, told
    /// apart like any reset.
    pub(crate) fn record_kill(&mut self, is_flashpoint: bool) {
        self.locked |= !is_flashpoint;
    }

    pub(crate) fn absorb(&mut self, v: &InstanceVisit) {
        if v.prefix != 0 {
            self.max_ctr = if self.prefix == v.prefix {
                self.max_ctr.max(v.max_ctr)
            } else {
                v.max_ctr
            };
            self.prefix = v.prefix;
        }
        self.trash.extend(v.trash.iter().copied());
        self.bosses.extend(v.bosses.iter().copied());
    }
}
