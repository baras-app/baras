//! What the backend tells the page without being asked. `tools/ipc/check_ipc.py` checks that each is sent and listened to

/// Path of the log
pub const ACTIVE_FILE_CHANGED: &str = "active-file-changed";
/// `AppConfig`
pub const CONFIG_CHANGED: &str = "config-changed";
/// `history::BackfillEvent`
pub const HISTORY_BACKFILL: &str = "history-backfill";
pub const HISTORY_UPDATED: &str = "history-updated";
/// Why
pub const HOTKEYS_UNAVAILABLE: &str = "hotkeys-unavailable";
/// `history::CleanupEvent`
pub const LOG_CLEANUP: &str = "log-cleanup";
pub const LOG_FILES_CHANGED: &str = "log-files-changed";
pub const NEW_SESSION_STARTED: &str = "new-session-started";
pub const OPERATION_TIMER_TICK: &str = "operation-timer-tick";
pub const OVERLAYS_AUTO_HIDDEN: &str = "overlays-auto-hidden-toast";
pub const OVERLAY_STATUS_CHANGED: &str = "overlay-status-changed";
/// `OverlayStepPatch`
pub const OVERLAY_STEP: &str = "overlay-step";
/// Name of the profile
pub const PROFILE_AUTO_SWITCHED: &str = "profile-auto-switched";
pub const SCREEN_CAPTURE_PERMISSION_REQUIRED: &str = "screen-capture-permission-required";
/// Id of the fight
pub const SELECT_ENCOUNTER: &str = "select-encounter";
pub const SESSION_ENDED: &str = "session-ended";
/// `SessionEvent`
pub const SESSION_UPDATED: &str = "session-updated";
/// Message, and whether it went well
pub const TRAY_TOAST: &str = "tray-toast";
pub const UPDATE_AVAILABLE: &str = "update-available";
/// Why
pub const UPDATE_FAILED: &str = "update-failed";
