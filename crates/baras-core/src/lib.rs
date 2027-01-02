//! What the BARAS app keeps on disk: its configuration, the history of logs, the log library and the characters
#![cfg_attr(not(test), warn(clippy::print_stdout, clippy::print_stderr))]

pub mod app_log;
pub mod characters;
pub mod config;
pub mod definitions;
pub mod history;
pub mod library;
pub mod log_folder;
#[cfg(any(target_os = "macos", all(test, unix)))]
pub mod mac_folders;
pub mod paths;
pub mod session_folders;
pub mod timer_prefs_migration;
pub mod user_files;
pub mod worker;
