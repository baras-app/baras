mod area_bosses;
mod area_definitions;
mod audio;
#[cfg(feature = "bundled")]
pub(crate) mod bundled;
mod challenge;
pub mod check;
pub mod condition;
mod counter;
mod definition;
mod edit;
mod entity_filter;
mod error;
mod loaded_boss;
mod loader;
mod phase;
mod placeholders;
pub(crate) mod seconds;
mod skipped;
mod timer_prefs_migration;
pub mod triggers;
mod version;

pub use area_bosses::AreaBosses;
pub use area_definitions::{AreaDefinitions, load_area_definitions};
pub use audio::*;
pub use challenge::*;
pub(crate) use condition::*;
pub use counter::*;
pub use definition::*;
pub use edit::{is_bare_boss_entry, load_bosses_for_edit, slugify};
pub use entity_filter::*;
pub use error::DslError;
pub use loaded_boss::LoadedBoss;
pub use loader::*;
pub use phase::*;
pub use placeholders::Placeholders;
pub(crate) use skipped::skipped_overlays;
pub use timer_prefs_migration::{
    MARKER as TIMER_PREFS_MARKER, Split, TimerMigrationReport, migrate_timer_preferences, split_timer,
};
pub use triggers::*;
pub use version::{ENCOUNTER_DSL_VERSION, parse_boss_config};
pub(crate) use version::{first_version, newer_version};
