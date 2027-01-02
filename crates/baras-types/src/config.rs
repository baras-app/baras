use crate::serde_defaults::{default_lockout_tiers, default_true};
use crate::{AudioSettings, DisplaySettings, OverlayProfile, OverlaySettings, history};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Hotkey Settings
// ─────────────────────────────────────────────────────────────────────────────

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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParselySettings {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// Legacy single guild: migrated into `guilds` on load, not written back when empty
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub guild: String,
    #[serde(default)]
    pub guilds: Vec<String>,
    #[serde(default)]
    pub selected_guild: Option<String>,
}

impl ParselySettings {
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
        if let Some(sel) = &self.selected_guild
            && !self.guilds.iter().any(|g| g == sel)
        {
            self.selected_guild = self.guilds.first().cloned();
        }
    }

    pub fn active_guild(&self) -> Option<&str> {
        if let Some(sel) = self.selected_guild.as_deref()
            && self.guilds.iter().any(|g| g == sel)
        {
            return Some(sel);
        }
        self.guilds.first().map(|s| s.as_str())
    }
}

/// Gear is not logged, so one value per discipline and character is the limit
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlacrityPreset {
    pub discipline: String,
    /// None = every character playing the discipline
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    pub alacrity_percent: f32,
}

impl AlacrityPreset {
    /// One naming the character wins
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

/// Of `config.toml` and the profile files. Raised when files written before need converting: the step goes in
/// `baras_core::config`'s `upgrade`
pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// 0 = from before files had one. Backend-owned
    #[serde(default)]
    pub config_version: u32,
    #[serde(default)]
    pub log_directory: String,
    #[serde(default)]
    pub log_cleanup: history::LogCleanup,
    #[serde(default = "default_true")]
    pub auto_scan_history: bool,
    /// None = `<config dir>/archive`. Changed only by the archive move command
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_directory: Option<String>,
    /// An unfinished archive move resumes from it at startup. Backend-owned
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_move_from: Option<String>,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub onedrive_note_dismissed: bool,
    #[serde(default)]
    pub tips: crate::TipState,
    /// None = Live; takes effect on restart. Changed only by the switch command
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_environment: Option<String>,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub replay_map_downloads: bool,
    #[serde(default)]
    pub web_overlay_enabled: bool,
    #[serde(default)]
    pub overlay_settings: OverlaySettings,
    #[serde(default)]
    pub overlay_behavior: crate::OverlayBehavior,
    /// 5-30 FPS while locked. Stored as `countdown_fps` so old `overlay_fps` values were dropped once
    #[serde(rename = "countdown_fps", default = "default_overlay_fps")]
    pub overlay_fps: u8,
    #[serde(default)]
    pub hotkeys: HotkeySettings,
    #[serde(default)]
    pub profiles: Vec<OverlayProfile>,
    #[serde(default)]
    pub active_profile_name: Option<String>,
    /// Profile file migration failed this session: `config.toml` keeps them until a later launch
    #[serde(skip)]
    pub profiles_pending_migration: bool,
    /// An unchanged context after a relog or restart leaves a hand-picked profile alone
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
    /// Pre-merge hide toggle: read once on load to turn `parsely_percentiles` off, never written
    #[serde(default, skip_serializing)]
    pub hide_percentiles: bool,
    #[serde(default)]
    pub show_log_ids: bool,
    #[serde(default = "default_true")]
    pub hide_small_log_files: bool,

    /// e.g. 15.4 for 15.4%
    #[serde(default = "default_alacrity")]
    pub alacrity_percent: f32,
    #[serde(default)]
    pub alacrity_presets: Vec<AlacrityPreset>,

    /// Milliseconds added to alacrity-scaled durations (e.g. network latency); negative shortens
    #[serde(default = "default_latency")]
    pub latency_ms: i16,
    #[serde(default)]
    pub last_viewed_changelog_version: Option<String>,
    #[serde(default)]
    pub european_number_format: bool,
    #[serde(default = "default_true")]
    pub parsely_percentiles: bool,
    #[serde(default)]
    pub display: DisplaySettings,

    /// Pre-theme-picker light switch: read once on load to seed `theme`, never written
    #[serde(default, skip_serializing)]
    pub light_theme: bool,

    /// Seeds `PullFilter::flashpoints`
    #[serde(default)]
    pub raid_summaries_include_flashpoints: bool,

    /// 0 = off; seeds `PullFilter::min_pull_secs`
    #[serde(default)]
    pub history_min_pull_secs: u32,

    /// Seeds `PullFilter::live_patch`
    #[serde(default = "default_true")]
    pub history_live_patch: bool,
    #[serde(default)]
    pub pvp_full_matches_only: bool,
    #[serde(default)]
    pub pvp_min_match_secs: u32,
    #[serde(default = "default_lockout_tiers")]
    pub lockout_tiers: [bool; 3],
    #[serde(default = "default_lockout_tiers")]
    pub clears_tiers: [bool; 3],
    #[serde(default)]
    pub data_explorer_auto_live: bool,
    #[serde(default)]
    pub overview_columns: crate::OverviewLayouts,

    /// Off by default: makes a bad OCR reading diagnosable at a few dozen PNGs per press
    #[serde(default)]
    pub ocr_debug_dump: bool,

    /// Off hides its hotkey, buttons and settings
    #[serde(default = "default_true")]
    pub ocr_enabled: bool,

    /// Oldest dumps are pruned before a new one, so it cannot fill a disk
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GameEnvironments {
    /// None = Live
    pub active: Option<String>,
    pub available: Vec<String>,
    /// Picked by the `--env` launch flag, so switching here has no effect
    pub set_by_flag: bool,
}

fn default_latency() -> i16 {
    80
}

/// confy uses this when no config file exists, so it needs the real defaults, not derived `false`s
impl Default for AppConfig {
    fn default() -> Self {
        Self::with_log_directory(String::new())
    }
}

impl AppConfig {
    /// A settings save may come from a page loaded before the backend changed fields it owns
    pub fn keep_backend_owned(&mut self, current: &AppConfig) {
        self.config_version = current.config_version;
        self.archive_directory = current.archive_directory.clone();
        self.archive_move_from = current.archive_move_from.clone();
        self.game_environment = current.game_environment.clone();
        // A save read before a profile switch carries the old layout: keep the switched-to one's
        if self.active_profile_name != current.active_profile_name {
            self.overlay_settings = current.overlay_settings.clone();
        }
        self.profiles = current.profiles.clone();
        self.active_profile_name = current.active_profile_name.clone();
        self.profiles_pending_migration = current.profiles_pending_migration;
        self.last_profile_context = current.last_profile_context.clone();
    }

    pub fn with_log_directory(log_directory: String) -> Self {
        Self {
            config_version: CONFIG_VERSION,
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
