//! The game's log folder and what BARAS remembers of the logs in it

mod area_index;
pub mod environment;
mod failed_scans;
mod log_files;
mod onedrive;
pub mod watcher;

pub use area_index::{
    FileAreaEntry, FileAreaIndex, LogAreaCache, SCAN_VERSION, default_cache_path, extract_areas_from_file,
};
pub use failed_scans::FailedScans;
pub use log_files::{DirectoryIndex, LogFileMetaData, extract_last_event_time, parse_log_filename};
pub use onedrive::{is_under_onedrive, onedrive_roots};
