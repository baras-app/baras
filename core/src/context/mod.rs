mod area_index;
mod config;
mod config_migrate;
mod cue;
pub mod environment;
mod error;
mod failed_scans;
mod game_clock;
mod game_time;
mod interner;
mod log_files;
mod onedrive;
mod parsely_credentials;
mod parser;
mod profile_context;
mod profile_resolve;
pub mod profile_store;
pub mod watcher;

pub use cue::{AlertText, Cue, CueKind, CueSource, CueState};
pub(crate) use cue::{CueQueue, FiredAlert};
pub use error::ConfigError;
pub use failed_scans::FailedScans;
pub(crate) use game_clock::GameClock;
pub use game_time::GameTime;
pub use onedrive::{is_under_onedrive, onedrive_roots};

pub use area_index::{
    FileAreaEntry, FileAreaIndex, LogAreaCache, SCAN_VERSION, default_cache_path, extract_areas_from_file,
};
pub use config::{
    AlertsOverlayConfig, AppConfig, AppConfigExt, BossHealthConfig, ChallengeColumns, ChallengeLayout,
    ChallengeOverlayConfig, Color, HotkeySettings, IconPosition, MAX_PROFILES, OverlayAppearanceConfig,
    OverlayPositionConfig, OverlayProfile, OverlaySettings, PersonalOverlayConfig, PersonalStat, PersonalStatCategory,
    RaidOverlaySettings, TimerOverlayConfig, overlay_colors,
};
pub use interner::{IStr, empty_istr, intern, resolve};
pub use log_files::{DirectoryIndex, LogFileMetaData, extract_last_event_time, parse_log_filename};
pub use parser::{DefinitionLoader, ParsingSession};
pub use profile_context::ProfileContextTracker;
pub use profile_resolve::{instance_context, resolve_profile};
