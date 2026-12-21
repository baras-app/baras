//! Signal handler bridging parser signals to the service

use super::operation_timer::secs_since;
use super::{MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent, raid_detection};
use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::context::{ProfileContextTracker, resolve};
use baras_core::encounter::CombatEncounter;
use baras_core::game_data::Discipline;
use baras_core::{GameSignal, SignalHandler};
use baras_overlay::{BossHealthData, NotesData, OverlayData};
use baras_types::{InstanceKind, OverlayType, ProfileContext};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;
use tracing::info;

/// Signal handler that tracks combat state and triggers metrics updates
pub(super) struct CombatSignalHandler {
    shared: Arc<SharedState>,
    trigger_tx: mpsc::Sender<MetricsTrigger>,
    /// Channel for frontend session updates (event-driven, not polled)
    session_event_tx: mpsc::UnboundedSender<SessionEvent>,
    /// Channel for overlay updates (to clear overlays on combat end)
    overlay_tx: mpsc::Sender<OverlayUpdate>,
    /// Channel for service commands (to reload area definitions on area change)
    cmd_tx: mpsc::Sender<ServiceCommand>,
    /// Local player entity ID (set on first DisciplineChanged)
    local_player_id: Option<i64>,
    /// Character, role and area of the local player, for profile auto-switching
    profile_context: ProfileContextTracker,
    /// A profile switch asked for mid-fight, sent when combat ends
    deferred_profile_context: Option<ProfileContext>,
    /// The tracker took its start from `SharedState::profile_context`
    profile_context_seeded: bool,
    /// Whether we've already requested the process monitor for this tailing session
    monitor_requested: bool,
    /// Whether the active boss definition has is_final_boss = true.
    /// Captured in BossEncounterDetected and consumed in CombatEnded.
    /// (The encounter arg in CombatEnded is already the new empty encounter,
    ///  so we must snapshot this flag earlier.)
    current_boss_is_final: bool,
}

impl CombatSignalHandler {
    pub(super) fn new(
        shared: Arc<SharedState>,
        trigger_tx: mpsc::Sender<MetricsTrigger>,
        session_event_tx: mpsc::UnboundedSender<SessionEvent>,
        overlay_tx: mpsc::Sender<OverlayUpdate>,
        cmd_tx: mpsc::Sender<ServiceCommand>,
    ) -> Self {
        let last_id = shared.last_player_id.load(Ordering::SeqCst);
        let local_player_id = if last_id != 0 { Some(last_id) } else { None };
        Self {
            shared,
            trigger_tx,
            session_event_tx,
            overlay_tx,
            cmd_tx,
            local_player_id,
            profile_context: ProfileContextTracker::default(),
            deferred_profile_context: None,
            profile_context_seeded: false,
            monitor_requested: false,
            current_boss_is_final: false,
        }
    }

    /// The profile context tracker. On first use it starts from the last context sent (previous
    /// log file, parse-worker restore, or the last run): the handler is built before the restore,
    /// and its first signals come from live lines after it.
    fn tracker(&mut self) -> &mut ProfileContextTracker {
        if !self.profile_context_seeded {
            self.profile_context_seeded = true;
            if let Some(last) = self.shared.profile_context.locked().clone() {
                self.profile_context.seed(last);
            }
        }
        &mut self.profile_context
    }

    /// Ask the service to switch profiles. Mid-fight the switch waits for combat to end, since
    /// loading a profile respawns the overlays. Outside live tailing nothing is sent or remembered.
    fn send_profile_context(&mut self, context: ProfileContext) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            self.profile_context.forget_sent();
        } else if self.shared.in_combat.load(Ordering::SeqCst) {
            self.deferred_profile_context = Some(context);
        } else if self
            .cmd_tx
            .try_send(ServiceCommand::AutoSwitchProfile {
                context: context.clone(),
            })
            .is_ok()
        {
            *self.shared.profile_context.locked() = Some(context);
        } else {
            self.profile_context.forget_sent();
        }
    }

    /// Kind of the area the player is in, from the profile context: it is also seeded from the
    /// parse-worker restore, so it stays right when the app attached mid-instance
    fn current_area_kind(&mut self) -> InstanceKind {
        self.tracker().instance().unwrap_or(InstanceKind::OpenWorld)
    }

    /// Drive the operation timer on entering or leaving an instance. Flashpoints and PvP time
    /// the whole visit; operations only name and track their instance here, the clock starts on
    /// the start region or first boss pull and stops on the final kill or the exit timeout.
    fn on_area_kind_changed(
        &mut self,
        prev: InstanceKind,
        new: InstanceKind,
        area_id: i64,
        difficulty_id: i64,
        name: String,
    ) {
        let timed_visit = |k| matches!(k, InstanceKind::Flashpoint | InstanceKind::Pvp);
        let mut timer = self.shared.operation_timer.locked();
        let mut tick = false;
        if new != InstanceKind::OpenWorld {
            if new == InstanceKind::Operation {
                // Joining a different instance (other operation and/or difficulty) ends the run
                let instance = (area_id, difficulty_id);
                if timer.is_running() && timer.op_instance.is_some_and(|i| i != instance) {
                    timer.stop_auto();
                    tick = true;
                }
                timer.op_instance = Some(instance);
                timer.clear_exited();
            }
            // Out in the open world the name stays: the overlay still shows whose run it was
            timer.operation_name = Some(name);
            if timed_visit(new) {
                timer.reset();
            }
        }
        if prev == InstanceKind::Operation && new != InstanceKind::Operation {
            timer.mark_exited();
        }
        if timed_visit(prev) && !timed_visit(new) {
            if timer.is_running() {
                timer.stop_auto();
            }
            tick = true;
        }
        if timed_visit(new) && !timer.is_running() && !timer.manually_stopped {
            timer.start();
            tick = true;
        }
        drop(timer);
        if tick {
            let _ = self.cmd_tx.try_send(ServiceCommand::EmitOperationTimerTick);
        }
    }

    /// Auto-start the operation timer from 0 if it isn't running and the user
    /// hasn't stopped it. Starts directly (not via command channel) to avoid the
    /// 1-second tick delay. Live mode only — historical replays must not drive it.
    ///
    /// reset() before start() zeroes time preserved from a previous op's
    /// final-boss auto-stop (area entry no longer resets operation timers).
    fn try_auto_start_operation_timer(&self) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }
        let mut timer = self.shared.operation_timer.locked();
        if !timer.is_running() && !timer.manually_stopped {
            timer.reset();
            timer.start();
            drop(timer);
            let _ = self.cmd_tx.try_send(ServiceCommand::EmitOperationTimerTick);
        }
    }
}

impl SignalHandler for CombatSignalHandler {
    fn handle_signal(&mut self, signal: &GameSignal, encounter: &baras_core::encounter::CombatEncounter) {
        // On first event processed, start monitoring the game process.
        // Always monitor so game_running state is accurate for stale detection.
        if !self.monitor_requested {
            self.monitor_requested = true;
            let _ = self.cmd_tx.try_send(ServiceCommand::StartProcessMonitor);
        }

        // Re-sync player identity from SharedState if unset. This handler is
        // constructed before the subprocess import stores the restored player
        // id/role, so a fresh-process restart mid-session would otherwise leave
        // it blind (breaking conversation auto-hide and role-change detection)
        // until the next DisciplineChanged signal at an area transition.
        if self.local_player_id.is_none() {
            let id = self.shared.last_player_id.load(Ordering::SeqCst);
            if id != 0 {
                self.local_player_id = Some(id);
            }
        }

        match signal {
            GameSignal::CombatStarted { .. } => {
                self.shared.in_combat.store(true, Ordering::SeqCst);
                let _ = self.trigger_tx.try_send(MetricsTrigger::CombatStarted);
                let _ = self.session_event_tx.send(SessionEvent::CombatStarted);
                // Always wipe a stale boss HP bar at the start of a new encounter.
                // With `clear_after_combat` disabled the bar persists post-combat, but
                // it must not linger into the next fight (e.g. trash after a boss).
                let _ = self
                    .overlay_tx
                    .try_send(OverlayUpdate::Data(OverlayData::BossHealth(BossHealthData {
                        force_clear: true,
                        ..Default::default()
                    })));
                // If overlays were auto-hidden for not-live, restore them — combat means live
                if self.shared.auto_hide.is_not_live_active() {
                    let _ = self
                        .overlay_tx
                        .try_send(OverlayUpdate::NotLiveStateChanged { is_live: true });
                }
            }
            GameSignal::CombatEnded { timestamp, success, .. } => {
                self.shared.in_combat.store(false, Ordering::SeqCst);
                if let Some(context) = self.deferred_profile_context.take() {
                    self.send_profile_context(context);
                }
                let _ = self.trigger_tx.try_send(MetricsTrigger::CombatEnded);
                let _ = self.session_event_tx.send(SessionEvent::CombatEnded);
                // Clear boss health and timer overlays
                let _ = self.overlay_tx.try_send(OverlayUpdate::CombatEnded);

                // Auto-stop operation timer when the final boss is KILLED (not wiped).
                // `success` comes from the signal and is set by determine_success() at the
                // emit site; `current_boss_is_final` was snapshotted at BossEncounterDetected
                // because `encounter` here is the new empty encounter (push_new_encounter()
                // already ran).
                //
                // Only in live mode — historical replays should not drive the timer.
                if self.shared.is_live_tailing.load(Ordering::SeqCst)
                    && self.current_boss_is_final
                    && *success
                {
                    let area_kind = self.current_area_kind();
                    if matches!(area_kind, InstanceKind::Operation | InstanceKind::Flashpoint) {
                        let mut timer = self.shared.operation_timer.locked();
                        if timer.is_running() {
                            // Use the game-log timestamp to subtract the grace-period lag
                            // (CombatEnded is dispatched ~3s after the actual kill event).
                            timer.stop_auto_at(*timestamp);
                        }
                        drop(timer);
                        let _ = self.cmd_tx.try_send(ServiceCommand::EmitOperationTimerTick);
                    }
                }
                // Only reset the final-boss flag on a successful kill. On a wipe the
                // group will retry the same boss, so we must keep the flag set so the
                // next CombatEnded (the actual kill) can stop the timer.
                if *success {
                    self.current_boss_is_final = false;
                }
            }
            GameSignal::PlayerInitialized { entity_id, name, .. } => {
                self.tracker().set_character(resolve(*name));
                // Emitted only for the local player, before the paired
                // DisciplineChanged. Adopting the ID here corrects the stale seed
                // restored from SharedState when a new log file belongs to a
                // different character than the previous session. The signal comes
                // from the discipline event matching the player identified by
                // AreaEntered or EnterCombat.
                if self.local_player_id != Some(*entity_id) {
                    self.local_player_id = Some(*entity_id);
                    self.shared.last_player_id.store(*entity_id, Ordering::SeqCst);
                    // A different character's casts must not linger
                    let _ = self
                        .overlay_tx
                        .try_send(OverlayUpdate::Data(OverlayData::AbilityCast(Default::default())));
                }

                let _ = self.session_event_tx.send(SessionEvent::PlayerInitialized);

                // Player just initialized — if not-live auto-hide is active, the
                // session is now live. Re-evaluate so overlays restore without
                // waiting for combat.
                if self.shared.auto_hide.is_not_live_active() {
                    let _ = self
                        .overlay_tx
                        .try_send(OverlayUpdate::NotLiveStateChanged { is_live: true });
                }
            }
            GameSignal::DisciplineChanged {
                entity_id,
                class_id,
                discipline_id,
                ..
            } => {
                // Update raid registry with discipline info for role icons
                self.shared
                    .raid_registry
                    .locked()
                    .update_discipline(*entity_id, *class_id, *discipline_id);
                // This may be the log identity a provisional slot is waiting
                // for; the raid tick re-matches when the flag is set.
                self.shared.roster_changed.store(true, Ordering::Relaxed);
                if self.local_player_id != Some(*entity_id) {
                    let _ = self.session_event_tx.send(SessionEvent::PlayerInitialized);
                }
                // Auto-switch profile on role change (only for local player)
                if self.local_player_id == Some(*entity_id)
                    && let Some(discipline) = Discipline::from_guid(*discipline_id) {
                        let new_role = discipline.role();
                        self.shared.last_player_role.store(new_role.to_u8(), Ordering::SeqCst);
                        let _ = self.cmd_tx.try_send(ServiceCommand::ApplyAlacrityPreset);
                        // Follows every AreaEntered and PlayerInitialized: one switch per zone-in at most
                        if let Some(context) = self.tracker().set_role(new_role) {
                            self.send_profile_context(context);
                        }
                    }
            }
            GameSignal::EffectApplied {
                effect_id,
                target_id,
                ..
            }
                // Check for conversation effect on local player
                if *effect_id == baras_core::game_data::effect_id::CONVERSATION
                    && self.local_player_id == Some(*target_id)
                => {
                    let _ = self.overlay_tx.try_send(OverlayUpdate::ConversationStarted);
                }
            GameSignal::EffectRemoved {
                effect_id,
                target_id,
                ..
            }
                // Check for conversation effect removed from local player
                if *effect_id == baras_core::game_data::effect_id::CONVERSATION
                    && self.local_player_id == Some(*target_id)
                => {
                    let _ = self.overlay_tx.try_send(OverlayUpdate::ConversationEnded);
                }
            GameSignal::AreaEntered {
                area_id,
                area_name,
                difficulty_id,
                timestamp,
                ..
            } => {
                let prev_kind = self.current_area_kind();
                self.tracker().set_area(*area_id, *difficulty_id);
                let new_kind = self.current_area_kind();
                // Note: Boss definitions are loaded synchronously in process_event via definition_loader
                let current = self.shared.current_area_id.load(Ordering::SeqCst);
                let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);
                if raid_detection::should_reset_on_area_entry(current, *area_id, is_live) {
                    self.shared
                        .raid_registry
                        .locked()
                        .clear();
                    self.shared
                        .ability_roster
                        .locked()
                        .clear();
                    self.shared.roster_changed.store(false, Ordering::Relaxed);
                    *self
                        .shared
                        .pvp_ocr_roster_started_at
                        .locked() = Some(*timestamp);
                    // The overlay renders its own copy of the slots; without a
                    // refresh it keeps showing the previous group's assignments.
                    let _ = self.cmd_tx.try_send(ServiceCommand::RefreshRaidFrames);
                    info!(area_id, "Cleared OCR roster on entering a new PvP area");
                } else if is_live && *area_id != current {
                    *self
                        .shared
                        .pvp_ocr_roster_started_at
                        .locked() = None;
                }
                if *area_id != current {
                    // Metric rebuilds keep the last encounter's enemies until a
                    // new encounter replaces them; leaving the warzone is the end.
                    if is_live
                        && baras_core::game_data::is_pvp_area(current)
                        && !baras_core::game_data::is_pvp_area(*area_id)
                    {
                        let _ = self
                            .overlay_tx
                            .try_send(OverlayUpdate::Data(OverlayData::EnemyFrames(Default::default())));
                    }
                    self.shared
                        .current_area_id
                        .store(*area_id, Ordering::SeqCst);
                    let _ = self.session_event_tx.send(SessionEvent::AreaChanged);
                    // Trigger area definition reload (will send notes or clear them)
                    let _ = self.cmd_tx.try_send(ServiceCommand::ReloadAreaDefinitions(*area_id));

                }
                // The game logs an instance entry twice, without and then with its difficulty,
                // so a zone-in reads as leaving to the open world and entering: both undo cleanly
                if is_live && prev_kind != new_kind {
                    let name = area_display_name(encounter, *area_id, area_name);
                    self.on_area_kind_changed(prev_kind, new_kind, *area_id, *difficulty_id, name);
                }
            }
            GameSignal::BossEncounterDetected {
                definition_idx,
                boss_name,
                ..
            } => {
                // Snapshot is_final_boss from this boss definition.
                // We must do it here because by the time CombatEnded fires, push_new_encounter()
                // has already run and encounter will be the new, empty encounter.
                self.current_boss_is_final = encounter
                    .boss_definitions()
                    .get(*definition_idx)
                    .is_some_and(|d| d.is_final_boss);

                // Send notes for this specific boss to the overlay
                if let Some(def) = encounter.boss_definitions().get(*definition_idx)
                        && let Some(notes) = &def.notes
                            && !notes.is_empty() {
                                let notes_data = NotesData {
                                    text: notes.clone(),
                                    boss_name: boss_name.clone(),
                                };
                                let _ = self.overlay_tx.try_send(OverlayUpdate::Data(OverlayData::Notes(notes_data)));
                            }

                // First boss pull: fallback start for operations without a
                // region-based `timer_start` (or if that region was never logged).
                if matches!(self.current_area_kind(), InstanceKind::Operation) {
                    self.try_auto_start_operation_timer();
                }
            }
            GameSignal::OperationTimerStart { entity_id, .. } => {
                // A player crossed the area's achievement start line.
                // A `[area.timer_start]` region is explicit opt-in, so no area-kind gate.
                info!(entity_id, "Operation timer start region crossed");
                self.try_auto_start_operation_timer();
            }
            GameSignal::InstanceReset { run_started, .. }
                // The group reset the operation: the running clock belongs to
                // the abandoned instance. Restart it from the new instance's
                // start line, or zero it until that (or the first boss pull).
                if self.shared.is_live_tailing.load(Ordering::SeqCst)
                    && matches!(self.current_area_kind(), InstanceKind::Operation)
                => {
                    let mut timer = self.shared.operation_timer.locked();
                    if timer.is_running() && !timer.manually_started {
                        timer.reset();
                        if let Some(at) = run_started {
                            timer.start_with_offset(secs_since(*at));
                        }
                        drop(timer);
                        info!(?run_started, "Operation timer restarted for a reset instance");
                        let _ = self.cmd_tx.try_send(ServiceCommand::EmitOperationTimerTick);
                    }
                }
            GameSignal::AbilityActivated {
                ability_id,
                ability_name,
                source_id,
                ..
            } if self.shared.is_overlay_active(OverlayType::AbilityCast)
                && self.local_player_id == Some(*source_id) =>
            {
                let _ = self.overlay_tx.try_send(OverlayUpdate::AbilityCast {
                    ability_id: *ability_id as u64,
                    name: resolve(*ability_name).to_string(),
                });
            }
            _ => {}
        }
    }
}

/// The area's name from its loaded definitions (the parser loads them before dispatching
/// AreaEntered), else as logged. PvP areas all show as "PvP".
fn area_display_name(encounter: &CombatEncounter, area_id: i64, logged: &str) -> String {
    if baras_core::game_data::is_pvp_area(area_id) {
        return "PvP".to_string();
    }
    encounter
        .boss_definitions()
        .iter()
        .find(|d| d.area_id == area_id)
        .filter(|d| !d.area_name.is_empty())
        .map_or_else(|| logged.to_string(), |d| d.area_name.clone())
}
