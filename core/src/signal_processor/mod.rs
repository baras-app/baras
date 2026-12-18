mod area;
mod emit;
pub mod handler;
mod players;
pub mod processor;
pub mod signal;
pub mod trigger_eval;

#[cfg(test)]
mod processor_tests;
#[cfg(test)]
mod pylons_tests;

pub use crate::encounter::lifecycle::tick_combat_state;
pub use handler::SignalHandler;
pub use processor::EventProcessor;
pub use signal::GameSignal;
pub use trigger_eval::FilterContext;
