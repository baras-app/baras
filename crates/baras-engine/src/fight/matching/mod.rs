//! Whether what happened in a fight is what a definition asks for

mod challenge;
#[cfg(test)]
mod challenge_tests;
mod entity;
mod source_target;
pub mod trigger_eval;

pub use challenge::ChallengeContext;
pub(crate) use challenge::{ChallengeConditionExt, ChallengeDefinitionExt, EntityInfo};
pub(crate) use entity::EntityFilterMatching;
pub use source_target::matches_source_target_filters;
pub(crate) use source_target::{filters_match, in_position};
