mod accumulator;
mod calculate;
mod entity_metrics;
mod events;
mod incoming_damage;
mod player_metrics;

use hashbrown::HashMap;

use crate::encounter::ShieldCredit;

pub use accumulator::MetricAccumulator;
pub(crate) use calculate::calculate_entity_metrics;
pub use entity_metrics::EntityMetrics;
pub(crate) use events::accumulate_data;
pub use incoming_damage::{INCOMING_DAMAGE_WINDOW_SECS, IncomingDamageRow, IncomingDamageTracker};
pub use player_metrics::PlayerMetrics;

#[derive(Debug, Clone, Default)]
pub struct MetricsState {
    pub accumulated_data: HashMap<i64, MetricAccumulator>,
    pub incoming_damage: IncomingDamageTracker,
    /// For per-encounter Parsely uploads
    pub first_event_line: Option<u64>,
    /// Includes grace period events
    pub last_event_line: Option<u64>,
    /// Dummy parses only: grace-window activations, counted once a later local-player damage event moves the end past
    /// them.
    pub(in crate::encounter) grace_actions: Vec<i64>,
}

impl MetricsState {
    pub fn credit_shielding(&mut self, credits: &[ShieldCredit]) {
        for c in credits {
            self.accumulated_data.entry(c.source_id).or_default().shielding_given += c.amount;
        }
    }

    #[inline]
    pub(crate) fn track_event_line(&mut self, line_number: u64) {
        if self.first_event_line.is_none() {
            self.first_event_line = Some(line_number);
        }
        self.last_event_line = Some(line_number);
    }
}
