//! Which server instance a visit belongs to, judged from NPC ids.
//!
//! Shared by Raid Summaries (runs stitched across logs) and the live session
//! (encounter sections), so both draw the line in the same place.

use hashbrown::HashSet;

use baras_types::history::InstanceVisit;

use crate::game_data::is_flashpoint;

/// What the visits of one instance (or its lockout) have shown so far.
#[derive(Debug, Clone, Default)]
pub struct InstanceLineage {
    /// 0 until a visit with an NPC is absorbed
    pub prefix: i64,
    pub max_ctr: i64,
    pub trash: HashSet<i64>,
    pub bosses: HashSet<i64>,
    /// A boss died in an operation: its visits stay one run from here on
    pub locked: bool,
}

impl InstanceLineage {
    /// Whether `v` is another visit to the same instance. Both sides must
    /// have seen an NPC; the caller decides what no evidence means.
    pub fn continues(&self, v: &InstanceVisit, same_character: bool) -> bool {
        if v.prefix != self.prefix {
            return self.locked && same_character;
        }
        // An NPC that already existed when the earlier visit ended
        if v.min_ctr <= self.max_ctr || self.locked {
            return true;
        }
        // Everything is newer: a reset shows as a killed boss or trash dying
        // again. An operation only gets here before its first boss kill:
        // deeper in, its trash types repeat and some packs come back.
        !(v.bosses.iter().any(|c| self.bosses.contains(c)) || v.trash.iter().any(|c| self.trash.contains(c)))
    }

    /// A boss died in `area_id`. Operations keep their old rule, where a
    /// kill ties every later visit to the run. A flashpoint run again is a
    /// new instance, told apart like any reset.
    pub fn record_kill(&mut self, area_id: i64) {
        self.locked |= !is_flashpoint(area_id);
    }

    pub fn absorb(&mut self, v: &InstanceVisit) {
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
