pub mod handler;
pub mod processor;
pub mod signal;
pub mod trigger_eval;

mod combat_state;
mod pvp_combat_state;

#[cfg(test)]
mod processor_tests;
#[cfg(test)]
mod pylons_tests;

pub use crate::encounter::mechanics::counter::{check_counter_signal_triggers, check_counter_timer_triggers};
pub use crate::encounter::mechanics::phase::{check_entity_phase_transitions, check_timer_phase_transitions};
pub use combat_state::tick_combat_state;
pub use handler::SignalHandler;
pub use processor::EventProcessor;
pub use signal::GameSignal;
pub use trigger_eval::FilterContext;
