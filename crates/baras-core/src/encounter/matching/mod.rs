//! Whether what happened in a fight is what a definition asks for

mod source_target;
pub mod trigger_eval;

pub use source_target::matches_source_target_filters;
