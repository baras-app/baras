//! Whether what happened in a fight is what a definition asks for

mod challenge;
mod entity;
mod source_target;
pub mod trigger_eval;

#[cfg(test)]
mod line_only_tests;

pub use challenge::ChallengeContext;
pub(crate) use challenge::{ChallengeConditionExt, ChallengeDefinitionExt, EntityInfo};
pub(crate) use entity::EntityFilterMatching;
pub(crate) use source_target::in_position;
pub use source_target::matches_source_target_filters;
