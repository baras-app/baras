use crate::mailbox;
use baras_overlay::{OverlayConfigUpdate, OverlayData, RaidGridLayout, platform};
use baras_types::events;
use std::borrow::Cow;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::Emitter;

use super::spawn::{PendingOverlay, spawn_overlay};
use super::state::{OverlayCommand, OverlayHandle, PositionEvent};
use super::{SharedOverlayState, get_appearance_for_type, resolved_appearance};
use crate::service::ServiceHandle;
use baras_types::{
    AppConfig, MetricType, OverlayAppearanceConfig, OverlayPositionConfig, OverlaySettings, OverlayType,
};

/// The router waits on overlay threads while hiding and showing: a hung one must not stop the rest
const UNRESPONSIVE_AFTER: Duration = Duration::from_secs(5);

type Started = (OverlayType, mailbox::Sender<OverlayCommand>);

pub struct OverlayManager;

impl OverlayManager {
    // ─────────────────────────────────────────────────────────────────────────
    // Spawn Operations
    // ─────────────────────────────────────────────────────────────────────────

    fn spawn(kind: OverlayType, settings: &OverlaySettings) -> PendingOverlay {
        let overlay = spawn_overlay(kind, settings);

        // Buffered; the overlay thread holds its first frame for the first of these.
        for cmd in Self::frame_commands(kind, settings) {
            overlay.handle.tx.send(cmd);
        }

        overlay
    }

    /// Checked, spawned and inserted under one lock, so a second toggle or an auto-hide waits
    /// for the whole batch: no overlay is spawned twice or left behind by a hide.
    fn start_overlays(
        kinds: impl IntoIterator<Item = OverlayType>,
        state: &SharedOverlayState,
        service: &ServiceHandle,
        settings: &OverlaySettings,
    ) -> Result<Vec<Started>, String> {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        let mut pending: Vec<PendingOverlay> = Vec::new();
        for kind in kinds {
            if !s.is_running(kind) && pending.iter().all(|p| p.handle.kind != kind) {
                pending.push(Self::spawn(kind, settings));
            }
        }

        let mut started = Vec::with_capacity(pending.len());
        for overlay in pending {
            let kind = overlay.handle.kind;
            match overlay.wait() {
                Ok(handle) => {
                    started.push((kind, handle.tx.clone()));
                    s.insert(handle);
                }
                Err(error) => tracing::error!(overlay = kind.config_key(), %error, "Overlay not opened"),
            }
        }
        service.sync_overlay_active(|kind| s.is_running(kind));
        if s.is_running(OverlayType::BossPriority) {
            service.set_board_models(true);
        }
        Ok(started)
    }

    /// A locked overlay only reads its commands once per poll interval (`locked_sleep_ms`), so
    /// every thread is told to stop before any is joined.
    async fn shutdown_all(handles: Vec<OverlayHandle>) {
        let mut threads = Vec::with_capacity(handles.len());
        for overlay in handles {
            overlay.tx.send(OverlayCommand::Shutdown);
            threads.push(overlay.handle);
        }
        let join = tokio::task::spawn_blocking(move || {
            for thread in threads {
                let _ = thread.join();
            }
        });
        if tokio::time::timeout(UNRESPONSIVE_AFTER, join).await.is_err() {
            tracing::warn!("An overlay did not close in time, continuing without it");
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Data Sending
    // ─────────────────────────────────────────────────────────────────────────

    pub fn sync_move_mode(tx: &mailbox::Sender<OverlayCommand>, move_mode: bool) {
        if move_mode {
            tx.send(OverlayCommand::SetMoveMode(true));
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Position Persistence
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn query_position(tx: &mailbox::Sender<OverlayCommand>) -> Option<PositionEvent> {
        let (pos_tx, pos_rx) = tokio::sync::oneshot::channel();
        tx.send(OverlayCommand::GetPosition(pos_tx));
        tokio::time::timeout(UNRESPONSIVE_AFTER, pos_rx).await.ok()?.ok()
    }

    pub fn position_to_config(pos: &PositionEvent) -> OverlayPositionConfig {
        let (monitor_id, x, y) = pos.home.clone();
        OverlayPositionConfig {
            x,
            y,
            width: pos.width,
            height: pos.height,
            monitor_id,
        }
    }

    pub async fn flush_positions(state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let moved = Self::dragged_positions(state).await;
        if moved.is_empty() {
            return Ok(());
        }
        service
            .set_config(|config| Self::place_dragged(state, config, &moved))
            .await
    }

    pub fn place_dragged(state: &SharedOverlayState, config: &mut AppConfig, moved: &[PositionEvent]) {
        let skip_raid = Self::raid_grid_previewed(state, &config.overlay_settings);
        for pos in moved {
            if !(skip_raid && pos.kind == OverlayType::Raid) {
                config
                    .overlay_settings
                    .set_position(pos.kind.config_key(), Self::position_to_config(pos));
            }
        }
    }

    /// The raid window is sized for an unsaved grid, so its geometry must not be
    /// saved against the saved grid (Discard restores the saved size and position)
    fn raid_grid_previewed(state: &SharedOverlayState, saved: &OverlaySettings) -> bool {
        let s = state.lock().unwrap_or_else(|p| p.into_inner());
        s.preview.as_ref().is_some_and(|p| {
            RaidGridLayout::from_config(&p.raid_overlay) != RaidGridLayout::from_config(&saved.raid_overlay)
        })
    }

    pub async fn save_positions_delayed(
        pending: Vec<(String, mailbox::Sender<OverlayCommand>)>,
        service: &ServiceHandle,
    ) {
        if pending.is_empty() {
            return;
        }

        // Give overlays a moment to be placed by compositor
        tokio::time::sleep(Duration::from_millis(100)).await;

        let mut positions = Vec::new();
        for (key, tx) in pending {
            if let Some(pos) = Self::query_position(&tx).await {
                positions.push((key, Self::position_to_config(&pos)));
            }
        }
        let saved = service
            .set_config(|config| {
                for (key, pos) in positions {
                    config.overlay_settings.set_position(&key, pos);
                }
            })
            .await;
        if let Err(e) = saved {
            tracing::warn!(error = %e, "Failed to save overlay positions");
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Config Updates
    // ─────────────────────────────────────────────────────────────────────────

    pub fn frame_commands(kind: OverlayType, settings: &OverlaySettings) -> impl Iterator<Item = OverlayCommand> {
        let key = kind.config_key();
        let scale = settings.list_scale(key).map(OverlayCommand::SetScale);
        let bar_gap = settings.bar_gap_for(key).map(OverlayCommand::SetBarGap);
        scale.into_iter().chain(bar_gap).chain([
            OverlayCommand::SetFrameStyle(settings.frame_style_for(key)),
            OverlayCommand::SetFontFamily(settings.font_family_for(key).to_string()),
        ])
    }

    pub fn create_config_update(
        kind: OverlayType,
        settings: &OverlaySettings,
        european_number_format: bool,
    ) -> OverlayConfigUpdate {
        let eu = european_number_format;
        match kind {
            OverlayType::Metric(metric_type) => {
                let appearance = get_appearance_for_type(settings, metric_type);
                let m = settings.metric_options_for(&appearance.overrides);
                OverlayConfigUpdate::Metric(
                    appearance,
                    m.show_empty_bars,
                    m.stack_from_bottom,
                    m.class_icon_mode,
                    eu,
                    settings.class_colors.clone(),
                )
            }
            OverlayType::Personal => {
                let personal_config = settings.personal_overlay.clone();
                OverlayConfigUpdate::Personal(personal_config, eu)
            }
            OverlayType::Raid => OverlayConfigUpdate::Raid(settings.raid_overlay.clone(), eu, true),
            OverlayType::BossHealth => {
                let boss_config = settings.boss_health.clone();
                OverlayConfigUpdate::BossHealth(boss_config, eu)
            }
            OverlayType::TimersA => {
                let timer_config = settings.timers_a_overlay.clone();
                OverlayConfigUpdate::TimersA(timer_config, eu)
            }
            OverlayType::TimersB => {
                let timer_config = settings.timers_b_overlay.clone();
                OverlayConfigUpdate::TimersB(timer_config, eu)
            }
            OverlayType::Challenges => {
                let appearance = resolved_appearance(settings, kind.config_key(), || {
                    OverlayAppearanceConfig::default_for_type(kind.config_key())
                });
                let options = settings.metric_options_for(&appearance.overrides);
                OverlayConfigUpdate::Challenge(
                    settings.challenge_overlay.clone(),
                    appearance,
                    options,
                    settings.class_colors.clone(),
                    eu,
                )
            }
            OverlayType::Alerts => {
                let alerts_config = settings.alerts_overlay.clone();
                OverlayConfigUpdate::Alerts(alerts_config, eu)
            }
            OverlayType::EffectsA => OverlayConfigUpdate::EffectsA(settings.effects_a.clone(), eu),
            OverlayType::EffectsB => OverlayConfigUpdate::EffectsB(settings.effects_b.clone(), eu),
            OverlayType::EffectsC => OverlayConfigUpdate::EffectsC(settings.effects_c.clone(), eu),
            OverlayType::Cooldowns => OverlayConfigUpdate::Cooldowns(settings.cooldown_tracker.clone(), eu),
            OverlayType::CooldownsB => OverlayConfigUpdate::CooldownsB(settings.cooldown_tracker_b.clone(), eu),
            OverlayType::DotTracker => OverlayConfigUpdate::DotTracker(settings.dot_tracker.clone(), eu),
            OverlayType::Notes => OverlayConfigUpdate::Notes(settings.notes_overlay.clone(), eu),
            OverlayType::CombatTime => OverlayConfigUpdate::CombatTime(settings.combat_time.clone(), eu),
            OverlayType::AbilityCast => OverlayConfigUpdate::AbilityCast(settings.ability_cast.clone()),
            OverlayType::PvpScorecard => OverlayConfigUpdate::PvpScorecard(settings.pvp_scorecard.clone(), eu),
            OverlayType::BossPriority => OverlayConfigUpdate::BossPriority(settings.boss_priority.clone()),
            OverlayType::OperationTimer => OverlayConfigUpdate::OperationTimer(settings.operation_timer.clone()),
            OverlayType::EnemyFrames => {
                OverlayConfigUpdate::EnemyFrames(settings.enemy_frames.clone(), settings.class_colors.clone(), eu)
            }
        }
    }

    /// The settings panel's unsaved preview when one is up, so showing an overlay mid-edit doesn't
    /// snap it back to the saved style
    fn spawn_settings<'a>(state: &SharedOverlayState, saved: &'a OverlaySettings) -> Cow<'a, OverlaySettings> {
        let Some(mut preview) = state.lock().ok().and_then(|s| s.preview.clone()) else {
            return Cow::Borrowed(saved);
        };
        preview.positions = saved.positions.clone();
        preview.enabled = saved.enabled.clone();
        Cow::Owned(preview)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // High-Level Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// With auto-hide active the overlay is enabled in config but not spawned (it appears when it clears).
    pub async fn show(kind: OverlayType, state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        service
            .set_config(|config| config.overlay_settings.set_enabled(kind.config_key(), true))
            .await?;
        let config = service.config().await;

        if !config.overlay_behavior.overlays_visible {
            return Ok(true);
        }

        if service.shared.auto_hide.is_hidden(kind) {
            return Ok(true);
        }

        Self::show_and_save(vec![kind], state, service, &config).await?;
        Self::check_offscreen(state).await;
        service.emit_overlay_status_changed();
        Ok(true)
    }

    async fn show_overlays(
        kinds: Vec<OverlayType>,
        state: &SharedOverlayState,
        service: &ServiceHandle,
        config: &AppConfig,
    ) -> Result<Vec<Started>, String> {
        let settings = Self::spawn_settings(state, &config.overlay_settings);
        let started = Self::start_overlays(kinds, state, service, &settings)?;
        let move_mode = state.lock().map_err(|e| e.to_string())?.move_mode;

        for (kind, tx) in &started {
            // Current settings the constructor does not take (e.g., european_number_format)
            let config_update = Self::create_config_update(*kind, &settings, config.european_number_format);
            tx.send(OverlayCommand::UpdateConfig(config_update));
            Self::sync_move_mode(tx, move_mode);
        }
        if move_mode {
            for (kind, _) in &started {
                Self::record_placement(state, Some(*kind)).await;
            }
        }
        Self::send_cached_data(&started, service).await;

        Ok(started)
    }

    async fn show_and_save(
        kinds: Vec<OverlayType>,
        state: &SharedOverlayState,
        service: &ServiceHandle,
        config: &AppConfig,
    ) -> Result<(), String> {
        let unsaved = Self::show_overlays(kinds, state, service, config)
            .await?
            .into_iter()
            .filter(|(kind, _)| {
                let position = config.overlay_settings.get_position(kind.config_key());
                position.monitor_id.is_none()
            })
            .map(|(kind, tx)| (kind.config_key().to_string(), tx))
            .collect();
        Self::save_positions_delayed(unsaved, service).await;
        Ok(())
    }

    /// Regardless of tailing state, so they don't appear empty
    async fn send_cached_data(started: &[Started], service: &ServiceHandle) {
        if started.is_empty() {
            return;
        }
        if let Some(data) = service.current_combat_data().await {
            let payloads = super::combat_payloads(&data, |kind| started.iter().any(|(k, _)| *k == kind));
            for (kind, payload) in payloads {
                if let Some((_, tx)) = started.iter().find(|(k, _)| *k == kind) {
                    tx.send(OverlayCommand::UpdateData(payload));
                }
            }
        }
        for (kind, tx) in started {
            if matches!(kind, OverlayType::Notes)
                && let Some(notes_data) = service.get_current_notes().await
            {
                tx.send(OverlayCommand::UpdateData(OverlayData::Notes(notes_data)));
            }
        }
    }

    fn unhidden_kinds(settings: &OverlaySettings, service: &ServiceHandle) -> Vec<OverlayType> {
        let mut kinds = Self::enabled_kinds(settings);
        kinds.retain(|kind| !service.shared.auto_hide.is_hidden(*kind));
        kinds
    }

    fn enabled_kinds(settings: &OverlaySettings) -> Vec<OverlayType> {
        let keys = settings.enabled_types();
        keys.iter()
            .filter_map(|key| OverlayType::from_config_key(key))
            .collect()
    }

    /// Defaults apply at spawn, so a running overlay is torn down and respawned.
    pub async fn reset_position(key: &str, state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let kind = OverlayType::from_config_key(key).ok_or_else(|| format!("Unknown overlay: {key}"))?;

        service
            .set_config(|config| {
                config.overlay_settings.positions.remove(key);
            })
            .await?;
        let config = service.config().await;

        let handle = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            s.offscreen.retain(|k| *k != kind);
            s.remove(kind)
        };
        let Some(handle) = handle else { return Ok(()) };
        Self::shutdown_all(vec![handle]).await;
        Self::show_and_save(vec![kind], state, service, &config).await
    }

    pub async fn hide(kind: OverlayType, state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        service
            .set_config(|config| config.overlay_settings.set_enabled(kind.config_key(), false))
            .await?;

        let handle = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if matches!(kind, OverlayType::Raid) {
                service.set_rearrange_mode(false);
            }
            let handle = s.remove(kind);
            service.sync_overlay_active(|kind| s.is_running(kind));
            handle
        };
        if kind == OverlayType::BossPriority {
            service.set_board_models(false);
        }

        if let Some(h) = handle {
            Self::shutdown_all(vec![h]).await;
        }

        Ok(true)
    }

    /// Always records intent in config; what auto-hide holds back spawns when it clears.
    pub async fn show_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<Vec<MetricType>, String> {
        service
            .set_config(|config| config.overlay_behavior.overlays_visible = true)
            .await?;
        let config = service.config().await;

        let shown = Self::unhidden_kinds(&config.overlay_settings, service);
        Self::show_and_save(shown, state, service, &config).await?;
        Self::check_offscreen(state).await;

        service.emit_overlay_status_changed();

        let shown_metric_types = state.lock().map_err(|e| e.to_string())?.running_metric_types();
        Ok(shown_metric_types)
    }

    /// For the tray and the hotkey, which have no page that reports a failure. With auto-hide active,
    /// `show_all` records intent but holds overlays back; a toast tells the user.
    pub async fn show_or_hide_all(show: bool, state: &SharedOverlayState, service: &ServiceHandle) {
        let result = if show {
            Self::show_all(state, service).await.map(drop)
        } else {
            Self::hide_all(state, service).await.map(drop)
        };
        if let Err(e) = result {
            tracing::error!(error = e, show, "Overlays not shown or hidden");
        }
        if show && service.shared.auto_hide.is_auto_hidden() {
            let _ = service.app_handle.emit(events::OVERLAYS_AUTO_HIDDEN, ());
        }
    }

    pub async fn hide_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        service
            .set_config(|config| config.overlay_behavior.overlays_visible = false)
            .await?;

        let handles = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            s.move_mode = false;
            s.placed.clear();
            s.offscreen.clear();
            s.drain()
        };

        Self::shutdown_all(handles).await;

        service.sync_overlay_active(|_| false);

        service.emit_overlay_status_changed();

        Ok(true)
    }

    /// Not persisted. Overlays the user is moving stay up: locking them applies the hide.
    async fn close_auto_hidden(state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let handles: Vec<_> = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if s.move_mode {
                return Ok(());
            }
            let hidden = OverlayType::all().filter(|kind| service.shared.auto_hide.is_hidden(*kind));
            let handles = hidden.filter_map(|kind| s.remove(kind)).collect();
            service.sync_overlay_active(|kind| s.is_running(kind));
            handles
        };
        Self::shutdown_all(handles).await;
        Ok(())
    }

    /// Touches windows only when the result differs. Combat shows the overlays whatever the other
    /// inputs say: there is no conversation in combat, and no combat without the live game.
    pub async fn reconcile_auto_hide(state: &SharedOverlayState, service: &ServiceHandle) {
        let shared = &service.shared;
        let config = service.config().await;
        let behavior = &config.overlay_behavior;
        let in_combat = shared.in_combat.load(Ordering::SeqCst)
            && shared.is_live_tailing.load(Ordering::SeqCst)
            && shared.game_running.load(Ordering::SeqCst);
        let out_of_combat = shared.auto_hide.time_out_of_combat(in_combat);
        // Unsaved settings and raid frames being rearranged are only seen on open overlays
        let is_editing =
            shared.rearrange_mode.load(Ordering::SeqCst) || state.lock().is_ok_and(|s| s.preview.is_some());
        let hides_all = !in_combat
            && ((behavior.hide_during_conversations && shared.auto_hide.is_in_conversation())
                || (behavior.hide_when_not_live && shared.is_session_not_live().await));
        let hides_idle = !in_combat
            && behavior.hide_out_of_combat
            && !is_editing
            && out_of_combat >= Duration::from_secs(behavior.hide_out_of_combat_secs.into());
        let is_kept = |kind: &OverlayType| behavior.keep_out_of_combat.iter().any(|key| key == kind.config_key());
        let hidden = OverlayType::all().filter(|kind| hides_all || (hides_idle && !is_kept(kind)));
        if !shared.auto_hide.set_hidden(hidden) {
            return;
        }
        let _ = Self::close_auto_hidden(state, service).await;
        if behavior.overlays_visible {
            let shown = Self::unhidden_kinds(&config.overlay_settings, service);
            let _ = Self::show_overlays(shown, state, service, &config).await;
        }
        service.emit_overlay_status_changed();
    }

    pub async fn toggle_move_mode(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        // Auto-hidden overlays are not spawned: unlocking brings them up, locking hides them again
        let unlocking = !state.lock().map_err(|e| e.to_string())?.move_mode;
        if unlocking && service.shared.auto_hide.is_auto_hidden() {
            let config = service.config().await;
            if config.overlay_behavior.overlays_visible {
                let enabled = Self::enabled_kinds(&config.overlay_settings);
                Self::show_and_save(enabled, state, service, &config).await?;
            }
        }

        let (txs, new_mode, raid_tx) = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if !s.any_running() {
                return Err("No overlays running".to_string());
            }
            s.move_mode = !s.move_mode;
            let txs: Vec<_> = s.all_txs().into_iter().cloned().collect();
            let raid_tx = s.get_tx(OverlayType::Raid).cloned();
            (txs, s.move_mode, raid_tx)
        };

        if new_mode
            && service.shared.rearrange_mode.swap(false, Ordering::SeqCst)
            && let Some(tx) = raid_tx
        {
            tx.send(OverlayCommand::SetRearrangeMode(false));
        }

        for tx in &txs {
            tx.send(OverlayCommand::SetMoveMode(new_mode));
        }

        if new_mode {
            Self::record_placement(state, None).await;
        } else {
            let saved = Self::flush_positions(state, service).await;
            state.lock().unwrap_or_else(|p| p.into_inner()).placed.clear();
            saved?;
            // An auto-hide that came up while the overlays were being moved
            if service.shared.auto_hide.is_auto_hidden() {
                Self::close_auto_hidden(state, service).await?;
            }
        }

        service.emit_overlay_status_changed();

        Ok(new_mode)
    }

    /// The config change applies it to every overlay thread (they read it each loop)
    pub async fn set_fps(service: &ServiceHandle, fps: u8) -> Result<(), String> {
        service.set_config(|config| config.overlay_fps = fps.clamp(5, 30)).await
    }

    pub async fn toggle_rearrange(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        let Some(raid_tx) = state
            .lock()
            .map_err(|e| e.to_string())?
            .get_tx(OverlayType::Raid)
            .cloned()
        else {
            return Ok(false);
        };
        let new_mode = !service.shared.rearrange_mode.fetch_xor(true, Ordering::SeqCst);
        raid_tx.send(OverlayCommand::SetRearrangeMode(new_mode));
        service.emit_overlay_status_changed();

        Ok(new_mode)
    }

    /// `flush` saves current positions into config first (keeps user moves); false after a profile
    /// load, whose positions must apply as-is.
    pub async fn refresh_settings(
        state: &SharedOverlayState,
        service: &ServiceHandle,
        flush: bool,
    ) -> Result<bool, String> {
        if flush {
            Self::flush_positions(state, service).await?;
        }
        // A save, discard or profile load ends the preview. Cleared after the flush, which uses it to
        // keep a previewed raid size out.
        state.lock().map_err(|e| e.to_string())?.preview = None;

        let config = service.config().await;
        let settings = &config.overlay_settings;
        let globally_visible = config.overlay_behavior.overlays_visible;

        let mut disabled = Vec::new();
        let mut to_start = Vec::new();

        for overlay_type in OverlayType::all() {
            let key = overlay_type.config_key();
            if settings.enabled.get(key).copied().unwrap_or(false) {
                to_start.push(overlay_type);
            } else if let Some(h) = state.lock().map_err(|e| e.to_string())?.remove(overlay_type) {
                // Removed under lock so no concurrent spawner can observe it as running
                // after we've taken the handle.
                disabled.push(h);
            }
        }
        // Turned off in these settings, not just hidden
        if !settings.is_enabled(OverlayType::BossPriority.config_key()) {
            service.set_board_models(false);
        }
        to_start.retain(|kind| globally_visible && !service.shared.auto_hide.is_hidden(*kind));
        let newly_spawned = Self::start_overlays(to_start, state, service, settings)?;

        Self::shutdown_all(disabled).await;

        let overlays: Vec<_> = {
            let s = state.lock().map_err(|e| e.to_string())?;
            s.all_overlays().into_iter().map(|(k, tx)| (k, tx.clone())).collect()
        };

        let monitors = platform::get_all_monitors();
        let mut raid_running = false;

        for (kind, tx) in overlays {
            if let Some(pos) = settings.positions.get(kind.config_key()) {
                // Positions are stored relative to their target monitor
                let (abs_x, abs_y) =
                    platform::resolve_absolute_position(pos.x, pos.y, pos.monitor_id.as_deref(), &monitors);
                // Size first: set_position clamps to the screen with the current size, so
                // a bottom-flush overlay that is shorter in this profile would be pushed up
                tx.send(OverlayCommand::SetSize(pos.width, pos.height));
                tx.send(OverlayCommand::SetPosition(abs_x, abs_y));
            }

            // The saved size above already fits the saved grid.
            let mut config_update = Self::create_config_update(kind, settings, config.european_number_format);
            if let OverlayConfigUpdate::Raid(_, _, resize) = &mut config_update {
                *resize = false;
                raid_running = true;
            }
            tx.send(OverlayCommand::UpdateConfig(config_update));
            for cmd in Self::frame_commands(kind, settings) {
                tx.send(cmd);
            }
        }

        Self::send_cached_data(&newly_spawned, service).await;
        // After initial data: a new raid starts empty, a grid change empties re-grown slots
        if raid_running {
            service.refresh_raid_frames().await;
        }

        Ok(true)
    }
}
