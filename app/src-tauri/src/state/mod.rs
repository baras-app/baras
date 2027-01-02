mod raid_registry;

pub use raid_registry::{RaidSlotRegistry, RegisteredPlayer};

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

use baras_analysis::query::QueryContext;
use baras_core::characters::CharacterStore;
use baras_core::history::{LibraryMeta, PullIndex};
use baras_core::log_folder::KnownLogs;
use baras_engine::log::LogEntry;
use baras_engine::timers::TimerPreferences;
use baras_engine::{GameTime, Settings, Talents};
use baras_types::{AppConfig, FolderProblem, OverlayType};

use crate::service::LiveSession;

// ─── Auto-Hide State ─────────────────────────────────────────────────────────

/// Only `OverlayManager::reconcile_auto_hide` decides and applies the hide; every
/// overlay spawn path checks `is_hidden()` before creating windows.
#[derive(Default)]
pub struct AutoHideState {
    in_conversation: AtomicBool,
    /// Game just launched: keeps the session not-live until a fresh log session with a new character
    /// registration is confirmed, so overlays don't flash on over the old log. Cleared by the parse worker.
    game_starting: AtomicBool,
    /// `None` in combat
    out_of_combat_since: Mutex<Option<Instant>>,
    /// One bit per `OverlayType` (see `overlay_bit`). Written only by the reconcile
    hidden: AtomicU64,
}

impl AutoHideState {
    /// Any overlay
    pub fn is_auto_hidden(&self) -> bool {
        self.hidden.load(Ordering::SeqCst) != 0
    }

    pub fn is_hidden(&self, kind: OverlayType) -> bool {
        self.hidden.load(Ordering::SeqCst) & overlay_bit(kind) != 0
    }

    /// Whether that changed anything
    pub fn set_hidden(&self, kinds: impl IntoIterator<Item = OverlayType>) -> bool {
        let mask = overlay_mask(kinds);
        self.hidden.swap(mask, Ordering::SeqCst) != mask
    }

    /// Counts from the first call when there was no combat yet
    pub fn time_out_of_combat(&self, in_combat: bool) -> Duration {
        let mut since = self.out_of_combat_since.locked();
        if in_combat {
            *since = None;
            return Duration::ZERO;
        }
        since.get_or_insert_with(Instant::now).elapsed()
    }

    pub fn is_in_conversation(&self) -> bool {
        self.in_conversation.load(Ordering::SeqCst)
    }

    pub fn set_in_conversation(&self, active: bool) {
        self.in_conversation.store(active, Ordering::SeqCst);
    }

    pub fn is_game_starting(&self) -> bool {
        self.game_starting.load(Ordering::SeqCst)
    }

    pub fn set_game_starting(&self, starting: bool) {
        self.game_starting.store(starting, Ordering::SeqCst);
    }
}

// ─── Shared State ────────────────────────────────────────────────────────────

/// Whoever holds two locks took them in this order: `session`, the `LiveSession` in it, `config` or `logs`, then a
/// `Mutex`. Two of those: `pull_index`, `library_meta`, `character_store`; or `raid_registry`, `ability_roster`.
pub struct SharedState {
    pub config: RwLock<AppConfig>,
    pub logs: RwLock<KnownLogs>,
    pub session: RwLock<Option<Arc<RwLock<LiveSession>>>>,
    /// Whether the engine has a fight, for whoever does not want to wait for the session
    pub in_combat: AtomicBool,
    pub watching: AtomicBool,
    pub folder_problem: Mutex<Option<FolderProblem>>,
    pub is_live_tailing: AtomicBool,
    pub raid_registry: Mutex<RaidSlotRegistry>,
    pub pull_index: Mutex<PullIndex>,
    pub library_meta: Mutex<LibraryMeta>,
    /// Fetched per boss at most once a UTC day
    pub parsely_ratings: crate::service::parsely_ratings::RatingsCache,
    pub character_store: Mutex<CharacterStore>,
    /// Also held while the picks are saved, so two edits cannot lose one
    pub talents: Mutex<Talents>,
    pub area_catalog: std::sync::OnceLock<Arc<baras_engine::facts::AreaCatalog>>,
    pub history_backfill_running: AtomicBool,
    /// `logs` has the whole folder and what was remembered, not just the newest log: a rescan can trust its diff
    pub index_ready: AtomicBool,
    /// Running / asked to run again meanwhile
    pub reading_logs: AtomicBool,
    pub read_logs_again: AtomicBool,
    /// Cleanup waits, what is known of archives stays
    pub archive_busy: AtomicBool,
    pub history_backfill_cancel: AtomicBool,
    /// So repeated clicks on a slow file do not pile up re-parses
    pub pending_opens: Mutex<HashSet<PathBuf>>,
    /// Built from every encounter file; dropped on each timer definition reload
    pub area_list: Mutex<Option<Vec<baras_types::AreaListItem>>>,
    pub timer_overlay_counts: Mutex<Option<baras_types::TimerOverlayCounts>>,
    /// OCR candidates. `player_disciplines` only learns a player on DisciplineChanged (entering combat),
    /// so pre-combat HOT/buff targets live only here; clearing the frames would make them unmatchable.
    pub ability_roster: Mutex<baras_raid_ocr::raid_detect::CandidateSet>,
    /// Candidates observed before this belong to an earlier group or match.
    pub pvp_ocr_roster_started_at: Mutex<Option<GameTime>>,
    pub roster_changed: AtomicBool,

    // ─── Overlay status flags (for skipping work when not needed) ───
    /// One bit per `OverlayType` (see `overlay_bit`)
    active_overlays: AtomicU64,
    /// Stays set while the overlay is only hidden
    pub boss_board_enabled: AtomicBool,
    /// Bypasses rendering gates
    pub rearrange_mode: AtomicBool,
    pub game_running: AtomicBool,
    pub auto_hide: AutoHideState,
    pub query_context: QueryContext,
    /// One per side (A, B), so the session's is never touched
    pub compare_query_contexts: [QueryContext; 2],
    pub compare_logs: [Mutex<Option<crate::service::compare::CompareLog>>; 2],
    pub compare_parse: tokio::sync::Mutex<()>,
    /// A request queued behind a parse skips its own once another log is wanted on its side
    pub compare_wanted: [Mutex<Option<PathBuf>>; 2],
    pub preview: Mutex<Option<crate::preview::ActivePreview>>,
}

impl SharedState {
    pub fn clear_definition_caches(&self) {
        *self.area_list.lock().unwrap_or_else(|p| p.into_inner()) = None;
        *self.timer_overlay_counts.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.parsely_ratings.forget_areas();
    }

    pub fn new(config: AppConfig) -> Self {
        let raid_slots = config.overlay_settings.raid_overlay.total_slots();
        Self {
            config: RwLock::new(config),
            logs: RwLock::new(KnownLogs::default()),
            session: RwLock::new(None),
            in_combat: AtomicBool::new(false),
            watching: AtomicBool::new(false),
            folder_problem: Mutex::new(None),
            is_live_tailing: AtomicBool::new(true),
            raid_registry: Mutex::new(RaidSlotRegistry::new(raid_slots)),
            pull_index: Mutex::new(PullIndex::default()),
            library_meta: Mutex::new(LibraryMeta::load()),
            parsely_ratings: Default::default(),
            character_store: Mutex::new(CharacterStore::load()),
            talents: Mutex::default(),
            area_catalog: std::sync::OnceLock::new(),
            history_backfill_running: AtomicBool::new(false),
            index_ready: AtomicBool::new(false),
            reading_logs: AtomicBool::new(false),
            read_logs_again: AtomicBool::new(false),
            archive_busy: AtomicBool::new(false),
            history_backfill_cancel: AtomicBool::new(false),
            pending_opens: Mutex::new(HashSet::new()),
            area_list: Mutex::new(None),
            timer_overlay_counts: Mutex::new(None),
            ability_roster: Mutex::new(baras_raid_ocr::raid_detect::CandidateSet::new()),
            pvp_ocr_roster_started_at: Mutex::new(None),
            roster_changed: AtomicBool::new(false),
            active_overlays: AtomicU64::new(0),
            boss_board_enabled: AtomicBool::new(false),
            rearrange_mode: AtomicBool::new(false),
            // Assume running until the process monitor says otherwise
            game_running: AtomicBool::new(true),
            auto_hide: AutoHideState::default(),
            query_context: QueryContext::new(),
            compare_query_contexts: [QueryContext::new(), QueryContext::new()],
            compare_logs: [Mutex::new(None), Mutex::new(None)],
            compare_parse: tokio::sync::Mutex::new(()),
            compare_wanted: [Mutex::new(None), Mutex::new(None)],
            preview: Mutex::new(None),
        }
    }

    pub fn is_overlay_active(&self, kind: OverlayType) -> bool {
        self.active_overlays.load(Ordering::SeqCst) & overlay_bit(kind) != 0
    }

    pub fn set_active_overlays(&self, kinds: impl IntoIterator<Item = OverlayType>) {
        self.active_overlays.store(overlay_mask(kinds), Ordering::SeqCst);
    }

    pub async fn is_session_not_live(&self) -> bool {
        if !self.is_live_tailing.load(Ordering::SeqCst) {
            return true;
        }

        if !self.game_running.load(Ordering::SeqCst) {
            return true;
        }

        if self.auto_hide.is_game_starting() {
            return true;
        }

        let session_guard = self.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return true;
        };

        if !session.read().await.player_confirmed() {
            return true;
        }

        // Only stale if the newest log file is blank (SWTOR created a new empty file: logout/restart)
        self.is_newest_log_empty().await
    }

    pub async fn is_newest_log_empty(&self) -> bool {
        let logs = self.logs.read().await;
        logs.folder.newest().is_some_and(LogEntry::is_empty)
    }

    /// Not before the whole folder is in them: that would forget the rest
    pub fn save_logs(&self, logs: &KnownLogs) {
        if self.index_ready.load(Ordering::SeqCst) {
            logs.save();
        }
    }

    pub async fn with_session<F, T>(&self, f: F) -> Option<T>
    where
        F: FnOnce(&mut LiveSession) -> T,
    {
        let session_lock = self.session.read().await;
        if let Some(session_arc) = &*session_lock {
            let mut session = session_arc.write().await;
            Some(f(&mut session))
        } else {
            None
        }
    }

    /// Without the timer preferences, which are not in the config
    pub async fn engine_settings(&self) -> Settings {
        let config = self.config.read().await;
        Settings {
            alacrity_percent: config.alacrity_percent,
            latency_ms: config.latency_ms,
            talents: self.talents.locked().clone(),
            timers: TimerPreferences::new(),
            timer_display: config.timer_display.clone(),
            boss_board: self.boss_board_enabled.load(Ordering::SeqCst),
        }
    }

    /// To the open log. Without `timers` it keeps the preferences it has
    pub async fn apply_engine_settings(&self, timers: Option<TimerPreferences>) {
        let settings = self.engine_settings().await;
        self.with_session(|session| {
            let timers = timers.unwrap_or_else(|| session.settings().timers.clone());
            session.set_settings(Settings { timers, ..settings });
        })
        .await;
    }

    pub async fn read_session<F, T>(&self, f: F) -> Option<T>
    where
        F: FnOnce(&LiveSession) -> T,
    {
        let session_lock = self.session.read().await;
        let session = session_lock.as_ref()?.read().await;
        Some(f(&session))
    }
}

fn overlay_mask(kinds: impl IntoIterator<Item = OverlayType>) -> u64 {
    kinds.into_iter().fold(0, |mask, kind| mask | overlay_bit(kind))
}

fn overlay_bit(kind: OverlayType) -> u64 {
    OverlayType::all().position(|k| k == kind).map_or(0, |i| 1 << i)
}

/// The data is plain state; one crashed task should not take every later lock with it.
pub trait MutexExt<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> MutexExt<T> for std::sync::Mutex<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
