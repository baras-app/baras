//! Tauri commands module
//!
//! All Tauri-invokable commands are centralized here for easy discovery.
//!
//! # Command Categories
//!
//! - `overlay` - Overlay show/hide, move mode, status, refresh
//! - `service` - Log files, tailing, config, session info, profiles
//! - `timers` - Encounter timer CRUD for the timer editor UI (LEGACY)
//! - `encounters` - Unified encounter item CRUD (NEW - replaces timers)
//! - `effects` - Effect definition CRUD for the effect editor UI
//! - `game_data` - Static game-data lookups (mirror abilities)
//! - `parsely` - Parsely.io log upload
//! - `replay` - Boss maps and map images for the Replay tab
//! - `url` - URL opening with portal support for Linux
//! - `archive` - Archive folder choice and move, OneDrive detection
//! - `environment` - Game environments (Live, PTS, …)
//! - `characters` - Character roster and store edits
//! - `window` - Main window display (zoom)

mod archive;
mod characters;
mod clipboard;
mod effects;
mod encounters;
mod environment;
mod game_data;
mod item_clipboard;
mod overlay;
mod parsely;
mod query;
mod replay;
mod service;
mod stream_overlay;
mod summary_card;
mod timer_prefs_edit;
mod url;
mod window;

// Re-export all commands for the invoke_handler
pub use archive::*;
pub use characters::*;
pub use clipboard::*;
pub use effects::*;
pub use encounters::*;
pub use environment::*;
pub use game_data::*;
pub use item_clipboard::*;
pub use overlay::*;
pub use parsely::*;
pub use query::*;
pub use replay::*;
pub use service::*;
pub use stream_overlay::*;
pub use summary_card::*;
pub use timer_prefs_edit::*;
pub use url::*;
pub use window::*;
