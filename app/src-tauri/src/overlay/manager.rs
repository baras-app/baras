//! Overlay lifecycle manager
//!
//! Provides a clean interface for spawning, shutting down, and updating overlays.
//! This consolidates the duplicated logic that was scattered across commands.

use baras_core::context::{OverlayPositionConfig, OverlaySettings};
use baras_overlay::{
    DotTrackerConfig, NotesConfig, OverlayConfigUpdate, OverlayData, RaidGridLayout, RaidOverlayConfig, platform,
};
use std::borrow::Cow;
use std::time::Duration;

use super::metrics::create_entries_for_type;
use super::spawn::{
    ability_cast_config, cooldown_config, create_ability_cast_overlay, create_ability_queue_overlay,
    create_alerts_overlay, create_boss_health_overlay, create_challenges_overlay, create_combat_time_overlay,
    create_cooldowns_overlay, create_dot_tracker_overlay, create_effects_overlay, create_enemy_frames_overlay,
    create_metric_overlay, create_notes_overlay, create_operation_timer_overlay, create_personal_overlay,
    create_pvp_scorecard_overlay, create_raid_overlay, create_timers_a_overlay, create_timers_b_overlay,
    effects_ab_config,
};
use super::state::{OverlayCommand, OverlayHandle, PositionEvent};
use super::types::{MetricType, OverlayType};
use super::{SharedOverlayState, get_appearance_for_type};
use crate::service::{CombatData, ServiceHandle};

/// Result of a spawn operation
pub struct SpawnResult {
    pub handle: OverlayHandle,
    pub needs_monitor_save: bool,
}

/// Overlay lifecycle manager - handles spawn, shutdown, and updates
pub struct OverlayManager;

impl OverlayManager {
    // ─────────────────────────────────────────────────────────────────────────
    // Spawn Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Spawn a single overlay of the given type.
    /// Returns the handle and whether the position needs to be saved.
    pub fn spawn(kind: OverlayType, settings: &OverlaySettings) -> Result<SpawnResult, String> {
        let position = settings.get_position(kind.config_key());
        let needs_monitor_save = position.monitor_id.is_none();

        let handle = match kind {
            OverlayType::Metric(metric_type) => {
                let appearance = get_appearance_for_type(settings, metric_type);
                let m = settings.metric_options_for(&appearance.overrides);
                create_metric_overlay(
                    metric_type,
                    position,
                    appearance,
                    m.show_empty_bars,
                    m.stack_from_bottom,
                    m.scaling_factor,
                    m.class_icon_mode,
                    m.font_scale,
                    m.dynamic_background,
                    m.show_background_bar,
                    m.gradient_intensity,
                )?
            }
            OverlayType::Personal => {
                let personal_config = settings.personal_overlay.clone();
                create_personal_overlay(position, personal_config)?
            }
            OverlayType::Raid => {
                let raid_settings = &settings.raid_overlay;
                let layout = RaidGridLayout::from_config(raid_settings);
                let raid_config: RaidOverlayConfig = raid_settings.clone().into();
                create_raid_overlay(position, layout, raid_config)?
            }
            OverlayType::BossHealth => {
                let boss_config = settings.boss_health.clone();
                create_boss_health_overlay(position, boss_config)?
            }
            OverlayType::TimersA => {
                let timer_config = settings.timers_a_overlay.clone();
                create_timers_a_overlay(position, timer_config)?
            }
            OverlayType::TimersB => {
                let timer_config = settings.timers_b_overlay.clone();
                create_timers_b_overlay(position, timer_config)?
            }
            OverlayType::Challenges => {
                let challenge_config = settings.challenge_overlay.clone();
                create_challenges_overlay(position, challenge_config)?
            }
            OverlayType::Alerts => {
                let alerts_config = settings.alerts_overlay.clone();
                create_alerts_overlay(position, alerts_config)?
            }
            OverlayType::EffectsA => {
                let buffs_config = settings.effects_a.clone();
                create_effects_overlay(kind, "Effects A", position, buffs_config)?
            }
            OverlayType::EffectsB => {
                let debuffs_config = settings.effects_b.clone();
                create_effects_overlay(kind, "Effects B", position, debuffs_config)?
            }
            OverlayType::EffectsC => {
                let effects_config = settings.effects_c.clone();
                create_effects_overlay(kind, "Effects C", position, effects_config)?
            }
            OverlayType::Cooldowns => {
                let cooldowns_config = settings.cooldown_tracker.clone();
                create_cooldowns_overlay(kind, position, cooldowns_config)?
            }
            OverlayType::CooldownsB => {
                let cooldowns_config = settings.cooldown_tracker_b.clone();
                create_cooldowns_overlay(kind, position, cooldowns_config)?
            }
            OverlayType::DotTracker => {
                let dot_config = settings.dot_tracker.clone();
                create_dot_tracker_overlay(position, dot_config)?
            }
            OverlayType::Notes => {
                let notes_config = settings.notes_overlay.clone();
                create_notes_overlay(position, notes_config)?
            }
            OverlayType::CombatTime => {
                let ct_config = settings.combat_time.clone();
                create_combat_time_overlay(position, ct_config)?
            }
            OverlayType::AbilityCast => create_ability_cast_overlay(position, &settings.ability_cast)?,
            OverlayType::PvpScorecard => create_pvp_scorecard_overlay(position, &settings.pvp_scorecard)?,
            OverlayType::OperationTimer => {
                let ot_config = settings.operation_timer.clone();
                create_operation_timer_overlay(position, ot_config)?
            }
            OverlayType::AbilityQueue => {
                let aq_config = settings.ability_queue.clone();
                create_ability_queue_overlay(position, aq_config)?
            }
            OverlayType::EnemyFrames => {
                let ef_config = settings.enemy_frames.clone();
                create_enemy_frames_overlay(position, ef_config, settings.class_colors.clone())?
            }
        };

        super::set_overlay_fps(settings.overlay_fps);
        // Apply the font and window style to the freshly-spawned overlay.
        // Buffered into the command channel; processed once the loop starts.
        // The overlay thread holds its first frame for the first of these.
        for cmd in Self::frame_commands(kind, settings) {
            let _ = handle.tx.try_send(cmd);
        }

        Ok(SpawnResult {
            handle,
            needs_monitor_save,
        })
    }

    /// Shutdown an overlay and return its final position for saving.
    pub async fn shutdown(handle: OverlayHandle) -> Option<PositionEvent> {
        // Request position before shutdown
        let (pos_tx, pos_rx) = tokio::sync::oneshot::channel();
        let _ = handle.tx.send(OverlayCommand::GetPosition(pos_tx)).await;
        let position = pos_rx.await.ok();

        // Send shutdown command and join on blocking thread pool (same as shutdown_no_position)
        let _ = handle.tx.send(OverlayCommand::Shutdown).await;
        tokio::task::spawn_blocking(move || {
            let _ = handle.handle.join();
        })
        .await
        .ok();

        position
    }

    /// Shutdown an overlay without getting position (for bulk operations).
    pub async fn shutdown_no_position(handle: OverlayHandle) {
        let _ = handle.tx.send(OverlayCommand::Shutdown).await;
        // Join on a blocking thread pool so we don't stall the Tokio async executor.
        // The overlay OS thread exits within one poll interval (≤100ms), but calling
        // std::thread::JoinHandle::join() directly from an async context would block
        // the worker thread for that duration — starving the router task and delaying
        // other Tauri commands, timer ticks, and overlay updates.
        tokio::task::spawn_blocking(move || {
            let _ = handle.handle.join();
        })
        .await
        .ok();
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Data Sending
    // ─────────────────────────────────────────────────────────────────────────

    /// Send initial data to a newly spawned overlay if available.
    pub async fn send_initial_data(
        kind: OverlayType,
        tx: &tokio::sync::mpsc::Sender<OverlayCommand>,
        combat_data: Option<&CombatData>,
    ) {
        let Some(data) = combat_data else { return };

        match kind {
            OverlayType::Metric(metric_type) => {
                if data.metrics.is_empty() {
                    return;
                }
                let entries = if metric_type == MetricType::IncomingDamage {
                    super::metrics::create_incoming_damage_entries(&data.incoming_damage, &data.metrics)
                } else {
                    create_entries_for_type(
                        metric_type,
                        &super::metrics::shared_metrics(&data.metrics),
                        data.player_entity_id,
                    )
                };
                let _ = tx
                    .send(OverlayCommand::UpdateData(OverlayData::Metrics(
                        baras_overlay::MetricData {
                            entries,
                            // Warzones hide cumulative totals, but Incoming Damage's
                            // total is the round total — keep it
                            hide_totals: data.is_warzone && metric_type != MetricType::IncomingDamage,
                        },
                    )))
                    .await;
            }
            OverlayType::Personal => {
                if let Some(stats) = data.to_personal_stats() {
                    let _ = tx.send(OverlayCommand::UpdateData(OverlayData::Personal(stats))).await;
                }
            }
            OverlayType::PvpScorecard => {
                let card = data.pvp_scorecard.clone();
                let _ = tx
                    .send(OverlayCommand::UpdateData(OverlayData::PvpScorecard(card)))
                    .await;
            }
            OverlayType::Challenges => {
                if let Some(challenges) = &data.challenges {
                    let _ = tx
                        .send(OverlayCommand::UpdateData(OverlayData::Challenges(challenges.clone())))
                        .await;
                }
            }
            OverlayType::CombatTime => {
                use baras_overlay::CombatTimeData;
                let _ = tx
                    .send(OverlayCommand::UpdateData(OverlayData::CombatTime(CombatTimeData {
                        encounter_time_secs: data.encounter_time_secs,
                    })))
                    .await;
            }
            OverlayType::OperationTimer => {
                // Operation timer gets data via dedicated tick task, not initial combat data
            }
            OverlayType::EnemyFrames => {
                let _ = tx
                    .send(OverlayCommand::UpdateData(OverlayData::EnemyFrames(
                        baras_overlay::EnemyFramesData {
                            frames: data.enemy_frames.clone(),
                        },
                    )))
                    .await;
            }
            OverlayType::Raid
            | OverlayType::BossHealth
            | OverlayType::TimersA
            | OverlayType::TimersB
            | OverlayType::Alerts
            | OverlayType::EffectsA
            | OverlayType::EffectsB
            | OverlayType::EffectsC
            | OverlayType::Cooldowns
            | OverlayType::CooldownsB
            | OverlayType::DotTracker
            | OverlayType::Notes
            | OverlayType::AbilityQueue
            | OverlayType::AbilityCast => {
                // These get data via separate update channels (bridge)
            }
        }
    }

    /// Sync move mode state with overlay.
    pub async fn sync_move_mode(tx: &tokio::sync::mpsc::Sender<OverlayCommand>, move_mode: bool) {
        if move_mode {
            let _ = tx.send(OverlayCommand::SetMoveMode(true)).await;
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Position Persistence
    // ─────────────────────────────────────────────────────────────────────────

    /// Query position from overlay and convert to config-relative coordinates.
    pub async fn query_position(tx: &tokio::sync::mpsc::Sender<OverlayCommand>) -> Option<PositionEvent> {
        let (pos_tx, pos_rx) = tokio::sync::oneshot::channel();
        let _ = tx.send(OverlayCommand::GetPosition(pos_tx)).await;
        pos_rx.await.ok()
    }

    /// Convert a PositionEvent to a config position (relative to monitor).
    pub fn position_to_config(pos: &PositionEvent) -> OverlayPositionConfig {
        OverlayPositionConfig {
            x: pos.x - pos.monitor_x,
            y: pos.y - pos.monitor_y,
            width: pos.width,
            height: pos.height,
            monitor_id: pos.monitor_id.clone(),
        }
    }

    /// Flush the positions of overlays the user dragged into config (for profile
    /// and settings saves while move mode is on)
    pub async fn flush_positions(state: &SharedOverlayState, config: &mut baras_core::context::AppConfig) {
        let skip_raid = Self::raid_grid_previewed(state, &config.overlay_settings);
        for pos in Self::dragged_positions(state).await {
            if skip_raid && matches!(pos.kind, OverlayType::Raid) {
                continue;
            }
            config
                .overlay_settings
                .set_position(pos.kind.config_key(), Self::position_to_config(&pos));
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

    /// Save overlay positions to config after a delay (for newly spawned overlays).
    pub async fn save_positions_delayed(
        pending: Vec<(String, tokio::sync::mpsc::Sender<OverlayCommand>)>,
        service: &ServiceHandle,
    ) {
        if pending.is_empty() {
            return;
        }

        // Give overlays a moment to be placed by compositor
        tokio::time::sleep(Duration::from_millis(100)).await;

        let mut config = service.config().await;
        for (key, tx) in pending {
            if let Some(pos) = Self::query_position(&tx).await {
                config
                    .overlay_settings
                    .set_position(&key, Self::position_to_config(&pos));
            }
        }
        let _ = service.update_config(config).await;
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Config Updates
    // ─────────────────────────────────────────────────────────────────────────

    /// Scale, font and window style for an overlay, with its overrides applied.
    pub fn frame_commands(kind: OverlayType, settings: &OverlaySettings) -> [OverlayCommand; 3] {
        let key = kind.config_key();
        [
            OverlayCommand::SetScale(settings.list_scale(key)),
            OverlayCommand::SetFrameStyle(settings.frame_style_for(key)),
            OverlayCommand::SetFontFamily(settings.font_family_for(key).to_string()),
        ]
    }

    /// Create a config update for an overlay type.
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
                    m.scaling_factor,
                    m.class_icon_mode,
                    m.font_scale,
                    m.dynamic_background,
                    eu,
                    m.show_background_bar,
                    settings.class_colors.clone(),
                    m.gradient_intensity,
                )
            }
            OverlayType::Personal => {
                let personal_config = settings.personal_overlay.clone();
                OverlayConfigUpdate::Personal(personal_config, eu)
            }
            OverlayType::Raid => {
                let raid_config: RaidOverlayConfig = settings.raid_overlay.clone().into();
                let layout = RaidGridLayout::from_config(&settings.raid_overlay);
                OverlayConfigUpdate::Raid(raid_config, layout, eu, true)
            }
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
                let challenge_config = settings.challenge_overlay.clone();
                OverlayConfigUpdate::Challenge(challenge_config, eu, settings.class_icon_mode)
            }
            OverlayType::Alerts => {
                let alerts_config = settings.alerts_overlay.clone();
                OverlayConfigUpdate::Alerts(alerts_config, eu)
            }
            OverlayType::EffectsA => {
                let cfg = effects_ab_config(&settings.effects_a, "Effects A");
                OverlayConfigUpdate::EffectsA(cfg, eu)
            }
            OverlayType::EffectsB => {
                let cfg = effects_ab_config(&settings.effects_b, "Effects B");
                OverlayConfigUpdate::EffectsB(cfg, eu)
            }
            OverlayType::EffectsC => {
                let cfg = effects_ab_config(&settings.effects_c, "Effects C");
                OverlayConfigUpdate::EffectsC(cfg, eu)
            }
            OverlayType::Cooldowns => {
                let cfg = cooldown_config(&settings.cooldown_tracker);
                OverlayConfigUpdate::Cooldowns(cfg, eu)
            }
            OverlayType::CooldownsB => {
                let cfg = cooldown_config(&settings.cooldown_tracker_b);
                OverlayConfigUpdate::CooldownsB(cfg, eu)
            }
            OverlayType::DotTracker => {
                let cfg = &settings.dot_tracker;
                let dot_config = DotTrackerConfig {
                    max_targets: cfg.max_targets,
                    icon_size: cfg.icon_size,
                    show_effect_names: cfg.show_effect_names,
                    show_source_name: cfg.show_source_name,
                    show_header: cfg.show_header,
                    show_countdown: cfg.show_countdown,
                    font_scale: cfg.font_scale,
                    dynamic_background: cfg.dynamic_background,
                    stack_from_bottom: cfg.stack_from_bottom,
                    right_align_icons: cfg.right_align_icons,
                    layout_bar: cfg.layout_bar,
                    show_border: cfg.show_border,
                    border_color: cfg.border_color,
                    bar_gradient: cfg.bar_gradient,
                };
                OverlayConfigUpdate::DotTracker(dot_config, eu)
            }
            OverlayType::Notes => {
                let cfg = &settings.notes_overlay;
                let notes_config = NotesConfig {
                    font_size: cfg.font_size,
                    font_color: cfg.font_color,
                    dynamic_background: cfg.dynamic_background,
                };
                OverlayConfigUpdate::Notes(notes_config, eu)
            }
            OverlayType::CombatTime => {
                use baras_overlay::CombatTimeConfig;
                let cfg = &settings.combat_time;
                let ct_config = CombatTimeConfig {
                    show_title: cfg.show_title,
                    font_scale: cfg.font_scale,
                    font_color: cfg.font_color,
                    dynamic_background: cfg.dynamic_background,
                    clear_after_combat: cfg.clear_after_combat,
                };
                OverlayConfigUpdate::CombatTime(ct_config, eu)
            }
            OverlayType::AbilityCast => OverlayConfigUpdate::AbilityCast(ability_cast_config(&settings.ability_cast)),
            OverlayType::PvpScorecard => OverlayConfigUpdate::PvpScorecard(settings.pvp_scorecard.clone(), eu),
            OverlayType::OperationTimer => {
                use baras_overlay::OperationTimerConfig;
                let cfg = &settings.operation_timer;
                let ot_config = OperationTimerConfig {
                    show_title: cfg.show_title,
                    font_scale: cfg.font_scale,
                    font_color: cfg.font_color,
                    dynamic_background: cfg.dynamic_background,
                };
                OverlayConfigUpdate::OperationTimer(ot_config)
            }
            OverlayType::AbilityQueue => {
                use baras_overlay::AbilityQueueConfig;
                let cfg = &settings.ability_queue;
                let aq_config = AbilityQueueConfig {
                    max_display: cfg.max_display,
                    font_scale: cfg.font_scale,
                    font_color: cfg.font_color,
                    gcd_color: cfg.gcd_color,
                    dynamic_background: cfg.dynamic_background,
                };
                OverlayConfigUpdate::AbilityQueue(aq_config)
            }
            OverlayType::EnemyFrames => {
                let cfg = &settings.enemy_frames;
                let ef_config = baras_overlay::EnemyFramesConfig {
                    show_target: cfg.show_target,
                    scale: cfg.scale,
                    class_colors: settings.class_colors.clone(),
                };
                OverlayConfigUpdate::EnemyFrames(ef_config, eu)
            }
        }
    }

    /// Settings a newly spawned overlay renders with: the settings panel's
    /// unsaved preview when one is up (placed and enabled as saved), so showing
    /// an overlay mid-edit doesn't snap it back to the saved style
    fn spawn_settings<'a>(state: &SharedOverlayState, saved: &'a OverlaySettings) -> Cow<'a, OverlaySettings> {
        let Some(mut preview) = state.lock().ok().and_then(|s| s.preview.clone()) else {
            return Cow::Borrowed(saved);
        };
        preview.positions = saved.positions.clone();
        preview.enabled = saved.enabled.clone();
        preview.overlays_visible = saved.overlays_visible;
        Cow::Owned(preview)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // High-Level Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Show a single overlay (enable + spawn if visible).
    /// Updates config and spawns overlay if global visibility is on.
    /// Respects auto-hide: if any auto-hide condition is active, the overlay is
    /// enabled in config but NOT spawned (it will appear when auto-hide clears).
    pub async fn show(kind: OverlayType, state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        // Update enabled state in config
        let mut config = service.config().await;
        config.overlay_settings.set_enabled(kind.config_key(), true);
        service.update_config(config.clone()).await?;

        // Only spawn if global visibility is enabled
        if !config.overlay_settings.overlays_visible {
            return Ok(true);
        }

        // Don't spawn if auto-hide is active — overlay is enabled in config
        // and will appear when auto-hide clears via temporary_show_all()
        if service.shared.auto_hide.is_auto_hidden() {
            return Ok(true);
        }

        Self::spawn_and_prime(kind, state, service, &config).await?;
        Self::check_offscreen(state).await;
        service.emit_overlay_status_changed();
        Ok(true)
    }

    /// Spawn an overlay (unless already running) and send it everything it needs
    /// to render immediately: config, move mode, cached combat data, notes.
    async fn spawn_and_prime(
        kind: OverlayType,
        state: &SharedOverlayState,
        service: &ServiceHandle,
        config: &baras_core::context::AppConfig,
    ) -> Result<(), String> {
        let settings = Self::spawn_settings(state, &config.overlay_settings);
        // Check if already running, spawn, and insert - all under lock to prevent race conditions
        // from rapid toggle clicks spawning duplicate overlays
        let (tx, needs_monitor_save, current_move_mode) = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if s.is_running(kind) {
                return Ok(());
            }
            // Spawn while holding lock (spawn is synchronous, so this is safe)
            let result = Self::spawn(kind, &settings)?;
            let tx = result.handle.tx.clone();
            let needs_monitor_save = result.needs_monitor_save;
            let mode = s.move_mode;
            s.insert(result.handle);
            (tx, needs_monitor_save, mode)
        };

        // Send config update so overlay gets current settings (e.g., european_number_format)
        let config_update = Self::create_config_update(kind, &settings, config.european_number_format);
        let _ = tx.send(OverlayCommand::UpdateConfig(config_update)).await;

        // Sync move mode
        Self::sync_move_mode(&tx, current_move_mode).await;
        Self::record_placement(state, Some(kind)).await;

        // Send initial data from cache if available (regardless of tailing state)
        let combat_data = service.current_combat_data().await;
        Self::send_initial_data(kind, &tx, combat_data.as_ref()).await;

        // For Notes overlay, send current notes immediately
        if matches!(kind, OverlayType::Notes)
            && let Some(notes_data) = service.get_current_notes().await
        {
            let _ = tx
                .send(OverlayCommand::UpdateData(OverlayData::Notes(notes_data)))
                .await;
        }

        // Save position if needed
        if needs_monitor_save {
            Self::save_positions_delayed(vec![(kind.config_key().to_string(), tx)], service).await;
        }

        // Update overlay status flag for effects loop optimization
        service.set_overlay_active(kind.config_key(), true);

        Ok(())
    }

    /// Forget an overlay's saved position so it returns to its default spot.
    /// Defaults apply at spawn, so a running overlay is torn down and respawned.
    pub async fn reset_position(key: &str, state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let kind = OverlayType::from_config_key(key).ok_or_else(|| format!("Unknown overlay: {key}"))?;

        let mut config = service.config().await;
        config.overlay_settings.positions.remove(key);
        service.update_config(config.clone()).await?;

        let handle = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            s.offscreen.retain(|k| *k != kind);
            s.remove(kind)
        };
        let Some(handle) = handle else { return Ok(()) };
        Self::shutdown_no_position(handle).await;
        Self::spawn_and_prime(kind, state, service, &config).await
    }

    /// Hide a single overlay (disable + shutdown if running).
    pub async fn hide(kind: OverlayType, state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        // Update enabled state in config
        let mut config = service.config().await;
        config.overlay_settings.set_enabled(kind.config_key(), false);
        service.update_config(config).await?;

        // Remove and shutdown if running
        let (handle, other_timer_running) = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if matches!(kind, OverlayType::Raid) {
                s.rearrange_mode = false;
                service.set_rearrange_mode(false);
            }

            // Check if the other timer overlay is still running (for edge case handling)
            let other_timer_running = match kind {
                OverlayType::TimersA => s.is_running(OverlayType::TimersB),
                OverlayType::TimersB => s.is_running(OverlayType::TimersA),
                _ => false,
            };

            (s.remove(kind), other_timer_running)
        };

        if let Some(h) = handle {
            Self::shutdown_no_position(h).await;
        }

        // Update overlay status flag for effects loop optimization
        // For timer overlays, only set to false if the other timer is also not running
        if matches!(kind, OverlayType::TimersA | OverlayType::TimersB) && other_timer_running {
            // Keep timer_overlay_active true since the other timer overlay is still running
        } else {
            service.set_overlay_active(kind.config_key(), false);
        }

        Ok(true)
    }

    /// Show all enabled overlays.
    /// Always records intent (overlays_visible=true) in config, but if auto-hide
    /// is active the overlays are not actually spawned — they will appear when
    /// auto-hide clears via temporary_show_all().
    pub async fn show_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<Vec<MetricType>, String> {
        // Update visibility in config (always — this records user intent)
        let mut config = service.config().await;
        config.overlay_settings.overlays_visible = true;
        service.update_config(config.clone()).await?;

        // If auto-hide is active, don't spawn — intent is recorded, overlays
        // will appear when auto-hide clears
        if service.shared.auto_hide.is_auto_hidden() {
            service.emit_overlay_status_changed();
            return Ok(vec![]);
        }

        let enabled_keys = config.overlay_settings.enabled_types();
        let settings = Self::spawn_settings(state, &config.overlay_settings);

        // Get combat data once for all overlays (always try, regardless of tailing state)
        let combat_data = service.current_combat_data().await;

        let mut shown_metric_types = Vec::new();
        let mut needs_monitor_save = Vec::new();

        for key in &enabled_keys {
            let Some(kind) = OverlayType::from_config_key(key) else {
                continue;
            };

            // Check if running, spawn, and insert - all under lock to prevent race conditions
            let spawn_result = {
                let mut s = state.lock().map_err(|e| e.to_string())?;
                if s.is_running(kind) {
                    if let OverlayType::Metric(mt) = kind {
                        shown_metric_types.push(mt);
                    }
                    continue;
                }
                // Spawn while holding lock (spawn is synchronous, so this is safe)
                let Ok(result) = Self::spawn(kind, &settings) else {
                    continue;
                };
                let tx = result.handle.tx.clone();
                let save_monitor = result.needs_monitor_save;
                s.insert(result.handle);
                (tx, save_monitor)
            };

            // Send config update so overlay gets current settings (e.g., european_number_format)
            let config_update = Self::create_config_update(kind, &settings, config.european_number_format);
            let _ = spawn_result.0.send(OverlayCommand::UpdateConfig(config_update)).await;

            // Send initial data
            Self::send_initial_data(kind, &spawn_result.0, combat_data.as_ref()).await;

            // For Notes overlay, send current notes immediately
            if matches!(kind, OverlayType::Notes)
                && let Some(notes_data) = service.get_current_notes().await
            {
                let _ = spawn_result
                    .0
                    .send(OverlayCommand::UpdateData(OverlayData::Notes(notes_data)))
                    .await;
            }

            // Track for position saving
            if spawn_result.1 {
                needs_monitor_save.push((key.clone(), spawn_result.0));
            }

            // Update overlay status flag for effects loop optimization
            service.set_overlay_active(key, true);

            if let OverlayType::Metric(mt) = kind {
                shown_metric_types.push(mt);
            }
        }

        // Save positions for overlays that needed monitor IDs
        Self::save_positions_delayed(needs_monitor_save, service).await;
        Self::check_offscreen(state).await;

        // Notify frontend to update UI buttons
        service.emit_overlay_status_changed();

        Ok(shown_metric_types)
    }

    /// Hide all running overlays.
    pub async fn hide_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        // Update visibility in config
        let mut config = service.config().await;
        config.overlay_settings.overlays_visible = false;
        service.update_config(config).await?;

        // Drain and shutdown all overlays
        let handles = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            s.move_mode = false;
            s.placed.clear();
            s.offscreen.clear();
            s.drain()
        };

        for handle in handles {
            Self::shutdown_no_position(handle).await;
        }

        Self::clear_all_overlay_active_flags(service);

        // Notify frontend to update UI buttons
        service.emit_overlay_status_changed();

        Ok(true)
    }

    /// Temporarily hide all overlays (does NOT persist to config).
    /// Used for auto-hide during conversations. Overlays the user is moving stay up:
    /// locking them applies the hide.
    pub async fn temporary_hide_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        // Drain and shutdown all overlays (no config update)
        let handles = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if s.move_mode {
                return Ok(false);
            }
            s.drain()
        };

        for handle in handles {
            Self::shutdown_no_position(handle).await;
        }

        Self::clear_all_overlay_active_flags(service);

        Ok(true)
    }

    /// Restore overlays after an auto-hide condition clears (does NOT modify config).
    /// Only respawns overlays if no auto-hide condition remains active and
    /// global visibility is still enabled in config.
    pub async fn temporary_show_all(state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let config = service.config().await;

        // Only restore if global visibility is still enabled in config
        if !config.overlay_settings.overlays_visible {
            return Ok(());
        }

        // Don't restore if another auto-hide condition is still active
        if service.shared.auto_hide.is_auto_hidden() {
            return Ok(());
        }

        let enabled_keys = config.overlay_settings.enabled_types();
        let settings = Self::spawn_settings(state, &config.overlay_settings);

        // Get combat data once for all overlays (always try, regardless of tailing state)
        let combat_data = service.current_combat_data().await;

        for key in &enabled_keys {
            let Some(kind) = OverlayType::from_config_key(key) else {
                continue;
            };

            // Check if running, spawn, and insert
            let spawn_result = {
                let mut s = state.lock().map_err(|e| e.to_string())?;
                if s.is_running(kind) {
                    continue;
                }
                let Ok(result) = Self::spawn(kind, &settings) else {
                    continue;
                };
                let tx = result.handle.tx.clone();
                s.insert(result.handle);
                tx
            };

            // Send config update so overlay gets current settings (e.g., european_number_format)
            let config_update = Self::create_config_update(kind, &settings, config.european_number_format);
            let _ = spawn_result.send(OverlayCommand::UpdateConfig(config_update)).await;

            // Send initial data
            Self::send_initial_data(kind, &spawn_result, combat_data.as_ref()).await;

            // For Notes overlay, send current notes immediately
            if matches!(kind, OverlayType::Notes)
                && let Some(notes_data) = service.get_current_notes().await
            {
                let _ = spawn_result
                    .send(OverlayCommand::UpdateData(OverlayData::Notes(notes_data)))
                    .await;
            }

            // Update overlay status flag
            service.set_overlay_active(key, true);
        }

        Ok(())
    }

    /// Toggle move mode for all overlays.
    /// Returns the new move mode state.
    pub async fn toggle_move_mode(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        let (txs, new_mode, raid_tx, was_rearranging) = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if !s.any_running() {
                return Err("No overlays running".to_string());
            }
            s.move_mode = !s.move_mode;
            let was_rearranging = s.rearrange_mode;
            if s.move_mode {
                s.rearrange_mode = false;
            }
            let txs: Vec<_> = s.all_txs().into_iter().cloned().collect();
            let raid_tx = s.get_tx(OverlayType::Raid).cloned();
            (txs, s.move_mode, raid_tx, was_rearranging)
        };

        // Turn off rearrange mode first if entering move mode
        if was_rearranging && new_mode {
            service.set_rearrange_mode(false);
            if let Some(ref tx) = raid_tx {
                let _ = tx.send(OverlayCommand::SetRearrangeMode(false)).await;
            }
        }

        // Broadcast move mode to all overlays
        for tx in &txs {
            let _ = tx.send(OverlayCommand::SetMoveMode(new_mode)).await;
        }

        if new_mode {
            Self::record_placement(state, None).await;
        } else {
            // Persist only the overlays the user dragged
            let positions = Self::dragged_positions(state).await;
            state.lock().unwrap_or_else(|p| p.into_inner()).placed.clear();

            let mut config = service.config().await;
            let skip_raid = Self::raid_grid_previewed(state, &config.overlay_settings);
            let mut changed = false;
            for pos in positions {
                if skip_raid && matches!(pos.kind, OverlayType::Raid) {
                    continue;
                }
                let key = pos.kind.config_key();
                let new_pos = Self::position_to_config(&pos);
                if config.overlay_settings.get_position(key) != new_pos {
                    config.overlay_settings.set_position(key, new_pos);
                    changed = true;
                }
            }
            if changed {
                service.update_config(config).await?;
            }
            // An auto-hide that came up while the overlays were being moved
            if service.shared.auto_hide.is_auto_hidden() {
                Self::temporary_hide_all(state, service).await?;
            }
        }

        // Notify frontend to update UI buttons
        service.emit_overlay_status_changed();

        Ok(new_mode)
    }

    /// Set the countdown overlays' locked redraw rate: persist it and apply it
    /// to every overlay thread (they read it each loop)
    pub async fn set_fps(service: &ServiceHandle, fps: u8) -> Result<(), String> {
        let fps = fps.clamp(5, 30);
        let mut config = service.config().await;
        config.overlay_settings.overlay_fps = fps;
        service.update_config(config).await?;
        super::set_overlay_fps(fps);
        Ok(())
    }

    /// Set the global overlay font family: persist it to config and broadcast
    /// to all running overlays so the change applies immediately to every one.
    pub async fn set_font_family(
        state: &SharedOverlayState,
        service: &ServiceHandle,
        family: String,
    ) -> Result<(), String> {
        // Persist the choice
        let mut config = service.config().await;
        config.overlay_settings.overlay_font_family = family;
        service.update_config(config.clone()).await?;

        // Broadcast to every running overlay that doesn't override the font
        let overlays: Vec<_> = {
            let s = state.lock().map_err(|e| e.to_string())?;
            s.all_overlays().into_iter().map(|(k, tx)| (k, tx.clone())).collect()
        };
        for (kind, tx) in overlays {
            let family = config.overlay_settings.font_family_for(kind.config_key()).to_string();
            let _ = tx.send(OverlayCommand::SetFontFamily(family)).await;
        }

        Ok(())
    }

    /// Toggle raid rearrange mode.
    pub async fn toggle_rearrange(state: &SharedOverlayState, service: &ServiceHandle) -> Result<bool, String> {
        let (raid_tx, new_mode) = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if !s.is_running(OverlayType::Raid) {
                return Ok(false);
            }
            s.rearrange_mode = !s.rearrange_mode;
            (s.get_tx(OverlayType::Raid).cloned(), s.rearrange_mode)
        };

        // Update shared state flag for rendering loop
        service.set_rearrange_mode(new_mode);

        if let Some(tx) = raid_tx {
            let _ = tx.send(OverlayCommand::SetRearrangeMode(new_mode)).await;
        }

        // Notify frontend to update UI buttons
        service.emit_overlay_status_changed();

        Ok(new_mode)
    }

    /// Refresh settings for all running overlays, starting/stopping overlays as needed.
    /// When `flush` is true, current overlay positions are saved into config first
    /// (preserving user-moved positions during normal settings edits).
    /// Set `flush` to false after a profile load — the new profile's positions
    /// should be applied as-is without being overwritten by the old overlay state.
    pub async fn refresh_settings(
        state: &SharedOverlayState,
        service: &ServiceHandle,
        flush: bool,
    ) -> Result<bool, String> {
        // Flush current overlay positions into config before reading it back.
        // Without this, refresh sends stale saved positions back to overlays,
        // resetting any moves the user made since the last position-save event.
        // Skipped on profile load — new profile positions must not be overwritten.
        if flush {
            let mut config = service.config().await;
            Self::flush_positions(state, &mut config).await;
            let _ = service.update_config(config).await;
        }
        // Back to the saved settings: a save, discard or profile load ends the preview.
        // Cleared after the flush, which uses it to keep a previewed raid size out.
        state.lock().map_err(|e| e.to_string())?.preview = None;

        let config = service.config().await;
        let settings = &config.overlay_settings;
        let globally_visible = settings.overlays_visible;
        super::set_overlay_fps(settings.overlay_fps);

        // Handle each overlay type, collecting newly spawned overlays for initial data
        let mut newly_spawned: Vec<(OverlayType, tokio::sync::mpsc::Sender<OverlayCommand>)> = Vec::new();

        for overlay_type in OverlayType::all() {
            let key = overlay_type.config_key();
            let enabled = settings.enabled.get(key).copied().unwrap_or(false);

            if !enabled {
                // Shutdown if running but disabled — remove under lock so no concurrent
                // spawner can observe it as running after we've taken the handle.
                let handle = state.lock().map_err(|e| e.to_string())?.remove(overlay_type);
                if let Some(h) = handle {
                    Self::shutdown_no_position(h).await;
                    service.set_overlay_active(key, false);
                }
            } else if enabled && globally_visible && !service.shared.auto_hide.is_auto_hidden() {
                // Spawn under lock if not already running — the is_running check and the
                // insert must be a single atomic lock scope to prevent a concurrent
                // temporary_show_all from also spawning the same overlay type, which
                // would create a duplicate ghost window on screen.
                // spawn() is synchronous so it is safe to call while holding the lock.
                let tx = {
                    let mut s = state.lock().map_err(|e| e.to_string())?;
                    if s.is_running(overlay_type) {
                        // Already running — nothing to do (temporary_show_all beat us here)
                        continue;
                    }
                    match Self::spawn(overlay_type, settings) {
                        Ok(result) => {
                            let tx = result.handle.tx.clone();
                            s.insert(result.handle);
                            tx
                        }
                        Err(_) => continue,
                    }
                };
                newly_spawned.push((overlay_type, tx));
                service.set_overlay_active(key, true);
            }
        }

        // Update config for all running overlays
        let overlays: Vec<_> = {
            let s = state.lock().map_err(|e| e.to_string())?;
            s.all_overlays().into_iter().map(|(k, tx)| (k, tx.clone())).collect()
        };

        // Get monitors once for position resolution
        let monitors = platform::get_all_monitors();
        let mut raid_running = false;

        for (kind, tx) in overlays {
            // Send position and size updates from profile
            if let Some(pos) = settings.positions.get(kind.config_key()) {
                // Convert relative position to absolute screen coordinates
                // Positions are stored relative to their target monitor
                let (abs_x, abs_y) =
                    platform::resolve_absolute_position(pos.x, pos.y, pos.monitor_id.as_deref(), &monitors);
                // Size first: set_position clamps to the screen with the current size, so
                // a bottom-flush overlay that is shorter in this profile would be pushed up
                let _ = tx.send(OverlayCommand::SetSize(pos.width, pos.height)).await;
                let _ = tx.send(OverlayCommand::SetPosition(abs_x, abs_y)).await;
            }

            // Send config update. The saved size above already fits the saved grid.
            let mut config_update = Self::create_config_update(kind, settings, config.european_number_format);
            if let OverlayConfigUpdate::Raid(_, _, _, resize) = &mut config_update {
                *resize = false;
                raid_running = true;
            }
            let _ = tx.send(OverlayCommand::UpdateConfig(config_update)).await;
            for cmd in Self::frame_commands(kind, settings) {
                let _ = tx.send(cmd).await;
            }
        }

        // Send initial data to newly spawned overlays so they don't appear empty
        if !newly_spawned.is_empty() {
            let combat_data = service.current_combat_data().await;
            for (kind, tx) in newly_spawned {
                Self::send_initial_data(kind, &tx, combat_data.as_ref()).await;

                if matches!(kind, OverlayType::Notes)
                    && let Some(notes_data) = service.get_current_notes().await
                {
                    let _ = tx
                        .send(OverlayCommand::UpdateData(OverlayData::Notes(notes_data)))
                        .await;
                }
            }
        }
        // After initial data: a new raid starts empty, a grid change empties re-grown slots
        if raid_running {
            service.refresh_raid_frames().await;
        }

        Ok(true)
    }

    /// Clear all overlay-active flags on the service so the effects loop
    /// stops computing data for overlays that are no longer running.
    fn clear_all_overlay_active_flags(service: &ServiceHandle) {
        service.set_overlay_active("raid", false);
        service.set_overlay_active("boss_health", false);
        service.set_overlay_active("timers", false);
        service.set_overlay_active("effects_a", false);
        service.set_overlay_active("effects_b", false);
        service.set_overlay_active("effects_c", false);
        service.set_overlay_active("cooldowns", false);
        service.set_overlay_active("cooldowns_b", false);
        service.set_overlay_active("dot_tracker", false);
        service.set_overlay_active("ability_cast", false);
    }
}
