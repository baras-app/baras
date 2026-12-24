use super::operation_timer::Now;
use super::operation_timer_driver::{OperationTimerDriver, detected_in};
use super::outgoing::{Outbox, Outgoing};
use super::{MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent, raid_detection};
use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::context::IStr;
use baras_core::context::{ProfileContextTracker, resolve};
use baras_core::game_data::effect_id::CONVERSATION;
use baras_core::game_data::{Discipline, is_pvp_area};
use baras_core::{CombatEncounter, GameSignal, SignalHandler, Step};
use baras_overlay::{BossHealthData, NotesData, OverlayData};
use baras_types::{InstanceKind, OverlayType, ProfileContext};
use chrono::NaiveDateTime;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tracing::info;

/// The app's own reactions to a log's signals. Shared state changes at once; messages are only collected.
pub(super) struct AppSignals {
    shared: Arc<SharedState>,
    /// Set on first DisciplineChanged
    local_player_id: Option<i64>,
    profile_context: ProfileContextTracker,
    /// Sent when combat ends
    deferred_profile_context: Option<ProfileContext>,
    profile_context_seeded: bool,
    monitor_requested: bool,
    timer: OperationTimerDriver,
}

impl AppSignals {
    pub(super) fn new(shared: Arc<SharedState>) -> Self {
        let last_id = shared.last_player_id.load(Ordering::SeqCst);
        let local_player_id = if last_id != 0 { Some(last_id) } else { None };
        Self {
            shared,
            local_player_id,
            profile_context: ProfileContextTracker::default(),
            deferred_profile_context: None,
            profile_context_seeded: false,
            monitor_requested: false,
            timer: OperationTimerDriver::default(),
        }
    }

    /// `encounter` is the current one after the step: once it ended a fight, the next
    pub(super) fn on_step(&mut self, step: &Step, encounter: &CombatEncounter, out: &mut Vec<Outgoing>) {
        for before in &step.before {
            self.on_step(before, encounter, out);
        }
        for (i, signal) in step.signals.iter().enumerate() {
            let fight = detected_in(&step.signals[i..], encounter);
            self.on_signal(signal, encounter, fight, out);
        }
    }

    /// On first use it starts from the last context sent (previous log file, parse-worker restore, or
    /// the last run): the handler is built before the restore, and its first signals come from live lines.
    fn tracker(&mut self) -> &mut ProfileContextTracker {
        if !self.profile_context_seeded {
            self.profile_context_seeded = true;
            if let Some(last) = self.shared.profile_context.locked().clone() {
                self.profile_context.seed(last);
            }
        }
        &mut self.profile_context
    }

    /// Mid-fight the switch waits for combat to end, since loading a profile respawns the overlays.
    /// Outside live tailing nothing is sent or remembered.
    fn send_profile_context(&mut self, context: ProfileContext, out: &mut Vec<Outgoing>) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            self.profile_context.forget_sent();
        } else if self.shared.in_combat.load(Ordering::SeqCst) {
            self.deferred_profile_context = Some(context);
        } else {
            *self.shared.profile_context.locked() = Some(context.clone());
            out.push(Outgoing::Command(ServiceCommand::AutoSwitchProfile { context }));
        }
    }

    /// From the profile context: it is also seeded from the parse-worker restore, so it stays right
    /// when the app attached mid-instance
    fn current_area_kind(&mut self) -> InstanceKind {
        self.tracker().instance().unwrap_or(InstanceKind::OpenWorld)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Signal Arms
    // ─────────────────────────────────────────────────────────────────────────

    fn on_combat_started(&mut self, out: &mut Vec<Outgoing>) {
        self.shared.in_combat.store(true, Ordering::SeqCst);
        out.push(Outgoing::Metrics(MetricsTrigger::CombatStarted));
        out.push(Outgoing::Session(SessionEvent::CombatStarted));
        // With `clear_after_combat` disabled the bar persists post-combat, but
        // it must not linger into the next fight (e.g. trash after a boss).
        out.push(overlay_data(OverlayData::BossHealth(BossHealthData {
            force_clear: true,
            ..Default::default()
        })));
        // No conversation in combat; combat shows the overlays while it lasts
        self.set_in_conversation(false, out);
    }

    fn on_combat_ended(&mut self, out: &mut Vec<Outgoing>) {
        self.shared.in_combat.store(false, Ordering::SeqCst);
        if let Some(context) = self.deferred_profile_context.take() {
            self.send_profile_context(context, out);
        }
        out.push(Outgoing::Metrics(MetricsTrigger::CombatEnded));
        out.push(Outgoing::Session(SessionEvent::CombatEnded));
        out.push(Outgoing::Overlay(OverlayUpdate::CombatEnded));
    }

    fn on_player_initialized(&mut self, entity_id: i64, name: IStr, out: &mut Vec<Outgoing>) {
        self.tracker().set_character(resolve(name));
        // Emitted only for the local player, before the paired DisciplineChanged. Adopting the ID here
        // corrects the stale seed restored from SharedState when a new log file belongs to another character.
        if self.local_player_id != Some(entity_id) {
            self.local_player_id = Some(entity_id);
            self.shared.last_player_id.store(entity_id, Ordering::SeqCst);
            // A different character's casts must not linger
            out.push(overlay_data(OverlayData::AbilityCast(Default::default())));
        }

        out.push(Outgoing::Session(SessionEvent::PlayerInitialized));

        // The session may be live now: restore overlays without waiting for combat
        if self.shared.auto_hide.is_auto_hidden() {
            out.push(Outgoing::Overlay(OverlayUpdate::AutoHideInputChanged));
        }
    }

    fn on_discipline_changed(&mut self, entity_id: i64, class_id: i64, discipline_id: i64, out: &mut Vec<Outgoing>) {
        self.shared
            .raid_registry
            .locked()
            .update_discipline(entity_id, class_id, discipline_id);
        // This may be the log identity a provisional slot is waiting
        // for; the raid tick re-matches when the flag is set.
        self.shared.roster_changed.store(true, Ordering::Relaxed);
        if self.local_player_id != Some(entity_id) {
            out.push(Outgoing::Session(SessionEvent::PlayerInitialized));
        }
        if self.local_player_id == Some(entity_id)
            && let Some(discipline) = Discipline::from_guid(discipline_id)
        {
            let new_role = discipline.role();
            self.shared.last_player_role.store(new_role.to_u8(), Ordering::SeqCst);
            out.push(Outgoing::Command(ServiceCommand::ApplyAlacrityPreset));
            // Follows every AreaEntered and PlayerInitialized: one switch per zone-in at most
            if let Some(context) = self.tracker().set_role(new_role) {
                self.send_profile_context(context, out);
            }
        }
    }

    fn set_in_conversation(&self, in_conversation: bool, out: &mut Vec<Outgoing>) {
        self.shared.auto_hide.set_in_conversation(in_conversation);
        out.push(Outgoing::Overlay(OverlayUpdate::AutoHideInputChanged));
    }

    fn on_area_entered(&mut self, area_id: i64, difficulty_id: i64, timestamp: NaiveDateTime, out: &mut Vec<Outgoing>) {
        self.tracker().set_area(area_id, difficulty_id);
        let current = self.shared.current_area_id.load(Ordering::SeqCst);
        let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);
        if raid_detection::should_reset_on_area_entry(current, area_id, is_live) {
            self.shared.raid_registry.locked().clear();
            self.shared.ability_roster.locked().clear();
            self.shared.roster_changed.store(false, Ordering::Relaxed);
            *self.shared.pvp_ocr_roster_started_at.locked() = Some(timestamp);
            // The overlay renders its own copy of the slots; without a
            // refresh it keeps showing the previous group's assignments.
            out.push(Outgoing::Command(ServiceCommand::RefreshRaidFrames));
            info!(area_id, "Cleared OCR roster on entering a new PvP area");
        } else if is_live && area_id != current {
            *self.shared.pvp_ocr_roster_started_at.locked() = None;
        }
        if area_id == current {
            return;
        }
        // Metric rebuilds keep the last encounter's enemies until a
        // new encounter replaces them; leaving the warzone is the end.
        if is_live && is_pvp_area(current) && !is_pvp_area(area_id) {
            out.push(overlay_data(OverlayData::EnemyFrames(Default::default())));
        }
        self.shared.current_area_id.store(area_id, Ordering::SeqCst);
        out.push(Outgoing::Session(SessionEvent::AreaChanged));
        // Definitions are already installed; notes and ratings follow async
        out.push(Outgoing::Command(ServiceCommand::AreaChanged(area_id)));
    }

    /// `fight`: the id of the one going on at the signal
    fn on_signal(&mut self, signal: &GameSignal, encounter: &CombatEncounter, fight: u64, out: &mut Vec<Outgoing>) {
        // Always monitor so game_running state is accurate for stale detection.
        if !self.monitor_requested {
            self.monitor_requested = true;
            out.push(Outgoing::Command(ServiceCommand::StartProcessMonitor));
        }

        // This handler is built before the subprocess import stores the restored player id/role, so a
        // restart mid-session would leave it blind (conversation auto-hide, role changes) until the next
        // DisciplineChanged.
        if self.local_player_id.is_none() {
            let id = self.shared.last_player_id.load(Ordering::SeqCst);
            if id != 0 {
                self.local_player_id = Some(id);
            }
        }

        let timer_prev_kind = OperationTimerDriver::wants(signal).then(|| self.current_area_kind());
        match signal {
            GameSignal::CombatStarted { .. } => self.on_combat_started(out),
            GameSignal::CombatEnded { .. } => self.on_combat_ended(out),
            GameSignal::PlayerInitialized { entity_id, name, .. } => self.on_player_initialized(*entity_id, *name, out),
            GameSignal::DisciplineChanged {
                entity_id,
                class_id,
                discipline_id,
                ..
            } => self.on_discipline_changed(*entity_id, *class_id, *discipline_id, out),
            GameSignal::EffectApplied {
                effect_id, target_id, ..
            } if *effect_id == CONVERSATION && self.local_player_id == Some(*target_id) => {
                self.set_in_conversation(true, out)
            }
            GameSignal::EffectRemoved {
                effect_id, target_id, ..
            } if *effect_id == CONVERSATION && self.local_player_id == Some(*target_id) => {
                self.set_in_conversation(false, out)
            }
            GameSignal::AreaEntered {
                area_id,
                difficulty_id,
                timestamp,
                ..
            } => self.on_area_entered(*area_id, *difficulty_id, *timestamp, out),
            GameSignal::BossEncounterDetected {
                definition_idx,
                boss_name,
                ..
            } => {
                if let Some(def) = encounter.boss_definitions().get(*definition_idx)
                    && let Some(notes) = &def.notes
                    && !notes.is_empty()
                {
                    let notes_data = NotesData {
                        text: notes.clone(),
                        boss_name: boss_name.clone(),
                    };
                    out.push(overlay_data(OverlayData::Notes(notes_data)));
                }
            }
            GameSignal::OperationTimerStart { entity_id, .. } => {
                info!(entity_id, "Operation timer start region crossed");
            }
            GameSignal::AbilityActivated {
                ability_id,
                ability_name,
                source_id,
                ..
            } if self.shared.is_overlay_active(OverlayType::AbilityCast)
                && self.local_player_id == Some(*source_id) =>
            {
                out.push(Outgoing::Overlay(OverlayUpdate::AbilityCast {
                    ability_id: *ability_id as u64,
                    name: resolve(*ability_name).to_string(),
                }));
            }
            _ => {}
        }
        if let Some(prev) = timer_prev_kind {
            let kind = self.current_area_kind();
            let live = self.shared.is_live_tailing.load(Ordering::SeqCst);
            if let Some(transition) = self.timer.forward(signal, encounter, fight, prev, kind, live)
                && self.shared.operation_timer.locked().apply(transition, Now::current())
            {
                out.push(Outgoing::OperationTimerTick);
            }
        }
    }
}

fn overlay_data(data: OverlayData) -> Outgoing {
    Outgoing::Overlay(OverlayUpdate::Data(data))
}

/// Until the app gets its steps from the `Engine`: each batch of signals as a step of its own
pub(super) struct SessionSignals {
    pub signals: AppSignals,
    pub outbox: Outbox,
}

impl SignalHandler for SessionSignals {
    fn handle_signal(&mut self, signal: &GameSignal, encounter: &CombatEncounter) {
        self.handle_signals(std::slice::from_ref(signal), encounter);
    }

    fn handle_signals(&mut self, signals: &[GameSignal], encounter: &CombatEncounter) {
        if signals.is_empty() {
            return;
        }
        let step = Step {
            signals: signals.to_vec(),
            ..Default::default()
        };
        let mut out = Vec::new();
        self.signals.on_step(&step, encounter, &mut out);
        self.outbox.send(out);
    }
}
