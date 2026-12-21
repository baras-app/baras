//! Hotkeys, Parsely, alacrity presets and AppConfig

use crate::serde_defaults::{default_lockout_tiers, default_true};
use crate::{AudioSettings, DisplaySettings, OverlayProfile, OverlaySettings, history};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Hotkey Settings
// ─────────────────────────────────────────────────────────────────────────────

/// Global hotkey configuration
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct HotkeySettings {
    #[serde(default)]
    pub toggle_visibility: Option<String>,
    #[serde(default)]
    pub toggle_move_mode: Option<String>,
    #[serde(default)]
    pub toggle_rearrange_mode: Option<String>,
    #[serde(default)]
    pub toggle_operation_timer: Option<String>,
    #[serde(default)]
    pub toggle_live_mode: Option<String>,
    #[serde(default)]
    pub detect_raid_names: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// App Config
// ─────────────────────────────────────────────────────────────────────────────

/// Parsely.io upload settings
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParselySettings {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// Legacy single-guild field. Older configs stored a single guild here;
    /// kept for backwards-compatible deserialization. Migrated into `guilds`
    /// on load and not written back out when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub guild: String,
    /// All configured guilds the user can upload to.
    #[serde(default)]
    pub guilds: Vec<String>,
    /// Last selected guild (used as the default in the upload modal).
    #[serde(default)]
    pub selected_guild: Option<String>,
}

impl ParselySettings {
    /// Migrate the legacy `guild: String` field into `guilds` + `selected_guild`.
    /// Idempotent — safe to call repeatedly.
    pub fn migrate_legacy(&mut self) {
        if !self.guild.is_empty() {
            if !self.guilds.iter().any(|g| g == &self.guild) {
                self.guilds.push(self.guild.clone());
            }
            if self.selected_guild.is_none() {
                self.selected_guild = Some(self.guild.clone());
            }
            self.guild.clear();
        }
        // Ensure selected_guild references a known guild (or is None).
        if let Some(sel) = &self.selected_guild
            && !self.guilds.iter().any(|g| g == sel)
        {
            self.selected_guild = self.guilds.first().cloned();
        }
    }

    /// Resolve the active guild for upload. Returns the selected guild if it's
    /// in the configured list, otherwise the first configured guild, otherwise None.
    pub fn active_guild(&self) -> Option<&str> {
        if let Some(sel) = self.selected_guild.as_deref()
            && self.guilds.iter().any(|g| g == sel)
        {
            return Some(sel);
        }
        self.guilds.first().map(|s| s.as_str())
    }
}

/// The alacrity a discipline runs at, optionally for one character only.
/// Gear is not logged, so one value per discipline and character is the limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlacrityPreset {
    /// Discipline display name, e.g. "Corruption"
    pub discipline: String,
    /// None applies to every character playing the discipline
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    pub alacrity_percent: f32,
}

impl AlacrityPreset {
    /// The preset for a character's discipline; one naming the character wins.
    pub fn find<'a>(presets: &'a [Self], discipline: &str, character: &str) -> Option<&'a Self> {
        let of = |named: bool| {
            presets.iter().find(|p| {
                p.discipline == discipline
                    && match &p.character {
                        Some(c) => named && c == character,
                        None => !named,
                    }
            })
        };
        of(true).or_else(|| of(false))
    }
}

// Keep the fixed browser-source URL below Windows' default TCP range
// (49152-65535), where outbound connections can otherwise claim the port.
pub const WEB_OVERLAY_PORT: u16 = 47684;
pub const WEB_OVERLAY_URL: &str = "http://127.0.0.1:47684/overlay";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub log_directory: String,
    /// Automatic log housekeeping (see Log Management)
    #[serde(default)]
    pub log_cleanup: history::LogCleanup,
    /// Scan new and out-of-date logs into the history store at startup
    #[serde(default = "default_true")]
    pub auto_scan_history: bool,
    /// Where archived logs are kept; None = `<config dir>/archive`. Changed
    /// only by the archive move command, never by a settings save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_directory: Option<String>,
    /// The folder an unfinished archive move still holds archives in; the
    /// move resumes from it at startup. Backend-owned like `archive_directory`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_move_from: Option<String>,
    /// The OneDrive note under the log folder setting was dismissed
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub onedrive_note_dismissed: bool,
    #[serde(default)]
    pub tips: crate::TipState,
    /// Game environment picked in Settings (None = Live); takes effect on restart.
    /// Backend-owned: changed only by the switch command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_environment: Option<String>,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    /// Agreed to downloading replay map images from the maps repository
    #[serde(default)]
    pub replay_map_downloads: bool,
    /// Serve the currently visible native overlays on a loopback-only web page.
    #[serde(default)]
    pub web_overlay_enabled: bool,
    #[serde(default)]
    pub overlay_settings: OverlaySettings,
    #[serde(default)]
    pub overlay_behavior: crate::OverlayBehavior,
    /// Redraw rate (5–30 FPS) of the countdown overlays (timers, effects,
    /// raid frames, alerts, cooldowns, DoTs) while locked. Stored as `countdown_fps` so the
    /// old `overlay_fps` values are dropped once and everyone starts at 30.
    #[serde(rename = "countdown_fps", default = "default_overlay_fps")]
    pub overlay_fps: u8,
    #[serde(default)]
    pub hotkeys: HotkeySettings,
    #[serde(default)]
    pub profiles: Vec<OverlayProfile>,
    #[serde(default)]
    pub active_profile_name: Option<String>,
    /// Moving the profiles into their own files failed this session: `config.toml` keeps
    /// holding them (and the live overlay settings) until a later launch moves them
    #[serde(skip)]
    pub profiles_pending_migration: bool,
    /// Context of the last profile auto-switch decision: an unchanged context after a relog or
    /// restart leaves a hand-picked profile alone
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_profile_context: Option<crate::ProfileContext>,
    #[serde(default)]
    pub parsely: ParselySettings,
    #[serde(default)]
    pub audio: AudioSettings,
    #[serde(default)]
    pub timer_display: crate::TimerDisplay,
    #[serde(default)]
    pub show_only_bosses: bool,
    /// Hide Parsely percentile badges in the Data Explorer (display only)
    #[serde(default)]
    pub hide_percentiles: bool,

    /// Show ability/entity IDs in the combat log.
    #[serde(default)]
    pub show_log_ids: bool,

    /// Hide log files smaller than 1MB in the file browser (enabled by default).
    #[serde(default = "default_true")]
    pub hide_small_log_files: bool,

    /// Player alacrity percentage (e.g., 15.4 for 15.4% alacrity).
    /// Used to calculate actual effect durations.
    #[serde(default = "default_alacrity")]
    pub alacrity_percent: f32,

    /// Saved alacrity values, applied when the local player's discipline changes
    #[serde(default)]
    pub alacrity_presets: Vec<AlacrityPreset>,

    /// Bias adjustment in milliseconds applied to alacrity-scaled effect durations.
    /// Positive lengthens, negative shortens; compensates for a consistent
    /// observed discrepancy (e.g. network latency).
    #[serde(default = "default_latency")]
    pub latency_ms: i16,

    /// Last version for which the changelog was shown.
    /// Used to show "What's New" popup only once per version.
    #[serde(default)]
    pub last_viewed_changelog_version: Option<String>,

    /// Use European number formatting (swap `.` and `,` in numbers).
    /// e.g., `1.50K` becomes `1,50K` and `1,500` becomes `1.500`.
    #[serde(default)]
    pub european_number_format: bool,

    /// Show Parsely percentiles on boss kills in the Data Explorer (fetches
    /// the boss's rating table from parsely.io, at most once a day).
    #[serde(default = "default_true")]
    pub parsely_percentiles: bool,

    /// Main window theme, text, spacing and motion (overlays are unaffected)
    #[serde(default)]
    pub display: DisplaySettings,

    /// Pre-theme-picker light switch: read once on load to seed `theme`, never written
    #[serde(default, skip_serializing)]
    pub light_theme: bool,

    /// Raid Summaries "Include flashpoints" switch, remembered across restarts
    /// (seeds `PullFilter::flashpoints`)
    #[serde(default)]
    pub raid_summaries_include_flashpoints: bool,

    /// Boss Statistics: pulls shorter than this are left out (0 = off);
    /// seeds `PullFilter::min_pull_secs`
    #[serde(default)]
    pub history_min_pull_secs: u32,

    /// History views: no patch picked means the live patch, not every patch
    /// (seeds `PullFilter::live_patch`)
    #[serde(default = "default_true")]
    pub history_live_patch: bool,

    /// PvP Statistics "Decided matches only" switch (arenas), remembered across restarts
    #[serde(default)]
    pub pvp_full_matches_only: bool,

    /// PvP Statistics "Ignore warzones under N s", remembered across restarts
    #[serde(default)]
    pub pvp_min_match_secs: u32,

    /// Characters tab: Story / Veteran / Master columns shown in the lockout matrix
    #[serde(default = "default_lockout_tiers")]
    pub lockout_tiers: [bool; 3],

    /// Statistics tab: Story / Veteran / Master columns shown in the Clears table
    #[serde(default = "default_lockout_tiers")]
    pub clears_tiers: [bool; 3],

    /// Automatically enter live mode when combat starts in the Data Explorer.
    /// When false, live mode must be activated manually via the Live button.
    #[serde(default)]
    pub data_explorer_auto_live: bool,

    /// Data Explorer overview table: columns shown and their order, per encounter kind
    #[serde(default)]
    pub overview_columns: crate::OverviewLayouts,

    /// Write the crops handed to OCR, and what came back, to disk on every
    /// detection. Off by default: it is what makes a bad reading diagnosable,
    /// at the cost of a few dozen PNGs per press.
    #[serde(default)]
    pub ocr_debug_dump: bool,

    /// Raid frame OCR name recognition as a whole: its hotkey, its buttons
    /// and its settings. Off hides all of it.
    #[serde(default = "default_true")]
    pub ocr_enabled: bool,

    /// How many detections to keep. The oldest dumps are pruned before a new
    /// one is written, so leaving the option on cannot fill a disk.
    #[serde(default = "default_ocr_debug_max_dumps")]
    pub ocr_debug_max_dumps: u32,
    /// The user has opened the encounter editor's "why a timer may not fire"
    /// help; until then its callout is emphasized
    #[serde(default)]
    pub log_limits_seen: bool,
}

fn default_overlay_fps() -> u8 {
    30
}

fn default_ocr_debug_max_dumps() -> u32 {
    100
}

fn default_alacrity() -> f32 {
    7.5
}

/// Game environments for the Settings picker
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GameEnvironments {
    /// The one this run uses; None = Live
    pub active: Option<String>,
    /// Non-Live environments, one per folder
    pub available: Vec<String>,
    /// Picked by the `--env` launch flag, so switching here has no effect
    pub set_by_flag: bool,
}

fn default_latency() -> i16 {
    80
}

/// confy falls back to this when no config file exists yet, so it must carry
/// the real defaults rather than derived `false`s
impl Default for AppConfig {
    fn default() -> Self {
        Self::with_log_directory(String::new())
    }
}

impl AppConfig {
    /// Settings saves send the whole config back, possibly from a page that
    /// loaded before the backend changed something it owns. Keep the
    /// backend's copy of those fields.
    pub fn keep_backend_owned(&mut self, current: &AppConfig) {
        self.archive_directory = current.archive_directory.clone();
        self.archive_move_from = current.archive_move_from.clone();
        self.game_environment = current.game_environment.clone();
        // Profiles change only through the profile commands and auto-switching. A save read
        // before a switch carries the old profile's layout: keep the switched-to one's.
        if self.active_profile_name != current.active_profile_name {
            self.overlay_settings = current.overlay_settings.clone();
        }
        self.profiles = current.profiles.clone();
        self.active_profile_name = current.active_profile_name.clone();
        self.profiles_pending_migration = current.profiles_pending_migration;
        self.last_profile_context = current.last_profile_context.clone();
    }

    /// Create a new AppConfig with the specified log directory.
    /// Other fields use their default values.
    pub fn with_log_directory(log_directory: String) -> Self {
        Self {
            log_directory,
            log_cleanup: history::LogCleanup::default(),
            auto_scan_history: true,
            archive_directory: None,
            archive_move_from: None,
            onedrive_note_dismissed: false,
            tips: Default::default(),
            game_environment: None,
            minimize_to_tray: false,
            replay_map_downloads: false,
            web_overlay_enabled: false,
            overlay_settings: OverlaySettings::default(),
            overlay_behavior: Default::default(),
            overlay_fps: default_overlay_fps(),
            hotkeys: HotkeySettings::default(),
            profiles: Vec::new(),
            active_profile_name: None,
            profiles_pending_migration: false,
            last_profile_context: None,
            parsely: ParselySettings::default(),
            audio: AudioSettings::default(),
            timer_display: crate::TimerDisplay::default(),
            show_only_bosses: false,
            hide_percentiles: false,
            show_log_ids: false,
            hide_small_log_files: true,
            alacrity_percent: 0.0,
            alacrity_presets: Vec::new(),
            latency_ms: 0,
            last_viewed_changelog_version: None,
            european_number_format: false,
            parsely_percentiles: true,
            display: DisplaySettings::default(),
            light_theme: false,
            raid_summaries_include_flashpoints: false,
            history_min_pull_secs: 0,
            history_live_patch: true,
            pvp_full_matches_only: false,
            pvp_min_match_secs: 0,
            lockout_tiers: [true; 3],
            clears_tiers: [true; 3],
            data_explorer_auto_live: false,
            overview_columns: Default::default(),
            ocr_debug_dump: false,
            ocr_enabled: true,
            ocr_debug_max_dumps: 100,
            log_limits_seen: false,
        }
    }
}

#[cfg(test)]
mod archive_setting_tests {
    use super::*;

    #[test]
    fn backend_owned_fields_survive_update() {
        let mut old = AppConfig::with_log_directory("/logs".into());
        old.archive_directory = Some("/mnt/big/archive".into());
        // A settings page that loaded before the move sends its stale copy
        let mut incoming = AppConfig::with_log_directory("/logs".into());
        incoming.archive_directory = None;
        old.archive_move_from = Some("/old/archive".into());
        incoming.keep_backend_owned(&old);
        assert_eq!(incoming.archive_directory.as_deref(), Some("/mnt/big/archive"));
        assert_eq!(incoming.archive_move_from.as_deref(), Some("/old/archive"));
    }

    #[test]
    fn old_config_without_new_fields_loads() {
        let cfg: AppConfig = toml::from_str("log_directory = \"/logs\"\n").unwrap();
        assert_eq!(cfg.archive_directory, None);
        assert!(!cfg.onedrive_note_dismissed);
        assert_eq!(cfg.archive_move_from, None);
        assert_eq!(cfg.log_directory, "/logs");
    }
}
