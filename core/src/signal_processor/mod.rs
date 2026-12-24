mod area;
mod emit;
mod players;
pub mod processor;
pub mod signal;
pub mod trigger_eval;

#[cfg(test)]
mod processor_tests;
#[cfg(test)]
mod pylons_tests;

pub use processor::EventProcessor;
pub use signal::GameSignal;
