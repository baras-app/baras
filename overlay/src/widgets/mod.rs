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
//! - [`IconTile`] - Square ability icon with wipe, border, countdown and corner counts
//! - [`PlayerBars`] - Bars of players with their class or discipline icon
//! - [`ListLayout`] - Places a list's title, rows and background

mod clock;
pub mod colors;
mod compound_row;
mod header;
mod icon_bar;
mod icon_tile;
mod icon_wipe;
mod labeled_value;
mod list_layout;
mod player_bars;
mod progress_bar;
mod ready_pulse;
mod text;
mod text_rows;

pub(crate) use clock::Clock;
pub use colors::*;
pub(crate) use compound_row::{CompoundLayout, CompoundRow, CompoundValue};
pub use header::{DIVIDER_THICKNESS, Footer, Header, Underline, draw_divider};
pub(crate) use icon_bar::IconBarRow;
pub(crate) use icon_tile::{IconBorder, IconCorner, IconText, IconTile, tile_icon};
pub(crate) use icon_wipe::{draw_icon_veil, draw_icon_wipe};
pub use labeled_value::LabeledValue;
pub(crate) use list_layout::{ListLayout, stacked_height};
pub(crate) use player_bars::{PlayerBar, PlayerBars};
pub use progress_bar::{ProgressBar, darken_color, draw_icon_placeholder, lighten_color};
pub(crate) use ready_pulse::ReadyPulses;
pub use text::{Align, TextLine, TextLook, draw_beside_icon, wrap_words};
pub(crate) use text_rows::{TextRow, TextRows, TextRowsStyle};
