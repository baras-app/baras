//! Reusable UI widgets for overlays
//!
//! These widgets provide building blocks for creating different overlay types.
//! Each widget renders to an `OverlayFrame`.
//!
//! # Available Widgets
//!
//! - [`ProgressBar`] - Horizontal progress bar with label and value
//! - [`LabeledValue`] - Key-value row with right-aligned value
//! - [`CompoundRow`] - Category label with multiple distributed values
//! - [`Clock`] - One big centered time with an optional title
//! - [`TextRows`] - Column of headings, labeled values and separators that fits the width
//! - [`Header`] - Section title with separator line
//! - [`Footer`] - Summary footer with separator and value
//! - [`IconBarRow`] - Bar row with a reserved icon column
//! - [`IconTile`] - Square ability icon with wipe, border and count

mod clock;
pub mod colors;
mod compound_row;
mod header;
mod icon_bar;
mod icon_tile;
mod icon_wipe;
mod labeled_value;
mod progress_bar;
mod ready_pulse;
mod text_rows;

pub use clock::Clock;
pub use colors::*;
pub use compound_row::{CompoundLayout, CompoundRow, CompoundValue};
pub use header::{Footer, Header, Underline, draw_separator};
pub use icon_bar::IconBarRow;
pub use icon_tile::IconTile;
pub use icon_wipe::{draw_icon_veil, draw_icon_wipe};
pub use labeled_value::LabeledValue;
pub use progress_bar::{ProgressBar, darken_color, draw_icon_placeholder, lighten_color};
pub use ready_pulse::ReadyPulses;
pub use text_rows::{TextRow, TextRows, TextRowsStyle};
