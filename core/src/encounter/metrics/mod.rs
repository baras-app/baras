//! Per-entity damage, healing, threat and action totals for the encounter

mod accumulator;
mod calculate;
mod entity_metrics;
mod events;
mod incoming_damage;
mod player_metrics;

use hashbrown::HashMap;

use crate::encounter::ShieldCredit;

pub use accumulator::MetricAccumulator;
pub use calculate::calculate_entity_metrics;
pub use entity_metrics::EntityMetrics;
pub(crate) use events::accumulate_data;
pub use incoming_damage::{INCOMING_DAMAGE_WINDOW_SECS, IncomingDamageRow, IncomingDamageTracker};
pub use player_metrics::PlayerMetrics;

#[derive(Debug, Clone, Default)]
pub struct MetricsState {
    /// Accumulated damage/healing/etc. data by entity ID
    pub accumulated_data: HashMap<i64, MetricAccumulator>,
    /// Damage taken by the local player, attributed per source entity
    pub incoming_damage: IncomingDamageTracker,
    /// Line number of the first event accumulated (for per-encounter Parsely uploads)
    pub first_event_line: Option<u64>,
    /// Line number of the last event accumulated (includes grace period events)
    pub last_event_line: Option<u64>,
    /// Dummy parses only: sources of grace-window ability activations, counted as
    /// actions once a later local-player damage event moves the end past them.
    pub(in crate::encounter) grace_actions: Vec<i64>,
}

impl MetricsState {
    /// Credit an accumulated event's shield absorbs to the shields' casters
    pub fn credit_shielding(&mut self, credits: &[ShieldCredit]) {
        for c in credits {
            self.accumulated_data.entry(c.source_id).or_default().shielding_given += c.amount;
        }
    }

    /// Track an event's line number for per-encounter Parsely uploads.
    /// Sets first_event_line if not yet set, always updates last_event_line.
    #[inline]
    pub(crate) fn track_event_line(&mut self, line_number: u64) {
        if self.first_event_line.is_none() {
            self.first_event_line = Some(line_number);
        }
        self.last_event_line = Some(line_number);
    }
}
