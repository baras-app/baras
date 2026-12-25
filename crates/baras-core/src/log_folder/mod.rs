//! The game's log folder and what BARAS remembers of the logs in it

mod area_index;
pub mod environment;
mod known_logs;
mod onedrive;
pub mod watcher;

use baras_engine::GameTime;
use baras_engine::internals::from_game_name;
use chrono::NaiveDate;

pub use area_index::FileAreaEntry;
pub use known_logs::KnownLogs;
pub use onedrive::{is_under_onedrive, onedrive_roots};

/// Only names exactly as the game writes them: cleanup rules archive and delete what is listed, so a log the player
/// renamed to keep must not be. `LogDate::from_name` reads those too.
pub fn parse_log_filename(filename: &str) -> Option<(NaiveDate, GameTime)> {
    from_game_name(filename).map(|started| (started.naive().date(), started))
}
