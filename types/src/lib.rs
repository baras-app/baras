//! Shared configuration types for BARAS
//!
//! This crate contains serializable configuration types that are shared between
//! the native backend (baras-core) and the WASM frontend (app-ui).

pub mod characters;
pub mod formatting;
pub mod frame_style;
pub mod history;
pub mod metric_template;
pub mod preview;
pub mod serde_defaults;

mod appearance;
mod audio;
mod commands;
mod config;
mod display;
mod dsl;
mod overlay;
mod query;
mod role;
mod timer_display;
mod tips;
mod ui_state;

pub use appearance::*;
pub use audio::*;
pub use commands::*;
pub use config::*;
pub use display::*;
pub use dsl::*;
pub use frame_style::{BarTrack, FrameStyle, FrameStyleOverride};
pub use overlay::*;
pub use query::*;
pub use role::Role;
pub use timer_display::*;
pub use tips::TipState;
pub use ui_state::*;
