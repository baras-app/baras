//! Domain Specific Language definitions
//!
//! This module contains stateless definitions parsed from TOML config files.
//! These are the building blocks for defining boss encounters, timers, effects, etc.
//!
//! - **audio**: Audio configuration for timers/alerts
//! - **definition**: Boss encounter definitions (entities, phases, counters, timers, challenges)
//! - **challenge**: Challenge metric tracking definitions
//! - **counter**: Counter definitions for tracking occurrences
//! - **entity_filter**: Entity matching/filtering
//! - **loader**: TOML loading and saving
//! - **phase**: Phase definitions for boss encounters
//! - **triggers**: Unified trigger system
//!
//! Note: Runtime state (phases, counters, HP) is tracked in `CombatEncounter`
//! which consolidates all encounter-scoped state.

mod area_definitions;
mod audio;
mod challenge;
pub mod condition;
mod counter;
mod definition;
mod edit;
mod entity_filter;
mod error;
mod legacy;
mod loaded_boss;
mod loader;
mod phase;
mod placeholders;
mod timer_prefs_migration;
pub mod triggers;

pub use area_definitions::{AreaDefinitions, load_area_definitions};
pub use audio::*;
pub use challenge::*;
pub(crate) use condition::*;
pub use counter::*;
pub use definition::*;
pub use edit::{is_bare_boss_entry, load_bosses_for_edit, slugify};
pub use entity_filter::*;
pub(crate) use error::DslError;
pub use legacy::{MIGRATED_MARKER, migrate_legacy_customs, opted_out_edit_target};
pub use loaded_boss::LoadedBoss;
pub use loader::*;
pub use phase::*;
pub use placeholders::Placeholders;
pub use timer_prefs_migration::{
    MARKER as TIMER_PREFS_MARKER, Split, TimerMigrationReport, migrate_timer_preferences, split_timer,
};
pub use triggers::*;
