//! Counter definitions for boss encounters

pub use baras_types::{ComparisonOp, CounterCondition, CounterDefinition, EffectStackConfig, StackAggregation};

// Re-export Trigger as CounterTrigger for backward compatibility during migration
pub use super::triggers::Trigger as CounterTrigger;
