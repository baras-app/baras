use super::operation_timer::timer_data;
use super::outgoing::Outgoing;
use super::{MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent, raid_detection};
use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::config::ProfileContextTracker;
use baras_engine::game_data::effect_id::CONVERSATION;
use baras_engine::game_data::{instance_context, is_pvp_area};
use baras_engine::{Engine, GameTime, Name, RunTimer, Signal, Step};
use baras_overlay::{BossHealthData, NotesData, OverlayData};
use baras_types::{Discipline, OverlayType, ProfileContext};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tracing::info;

/// The app's own reactions to a log's signals. Shared state changes at once; messages are only collected.
pub(super) struct AppSignals {
    shared: Arc<SharedState>,
    local_player_id: Option<i64>,
    /// 0 = unknown
    area_id: i64,
    profile_context: ProfileContextTracker,
    /// Sent when combat ends
    deferred_profile_context: Option<ProfileContext>,
    monitor_requested: bool,
    run_timer: RunTimer,
}

impl AppSignals {
    /// `engine` can be past lines whose signals nobody saw: those the parse worker read.
    /// `last_context`: a new log with an unchanged context leaves a hand-picked profile alone.
    pub(super) fn new(
        shared: Arc<SharedState>,
        engine: &Engine,
        last_context: Option<ProfileContext>,
        out: &mut Vec<Outgoing>,
    ) -> Self {
        let context = known_context(engine);
        if let Some(context) = context.clone() {
            out.push(Outgoing::Command(ServiceCommand::AutoSwitchProfile { context }));
        }
        let mut profile_context = ProfileContextTracker::default();
        if let Some(context) = context.or(last_context) {
            profile_context.seed(context);
        }
        let player = engine.player().filter(|_| engine.player_confirmed());
        Self {
            shared,
            local_player_id: player.map(|player| player.id),
            area_id: engine.area().map_or(0, |area| area.id),
            profile_context,
            deferred_profile_context: None,
            monitor_requested: false,
            run_timer: RunTimer::default(),
        }
    }

    /// `engine` is after the step
    pub(super) fn on_step(&mut self, step: &Step, engine: &Engine, out: &mut Vec<Outgoing>) {
        self.shared.in_combat.store(engine.fight().is_some(), Ordering::SeqCst);
        for signal in &step.signals {
            self.on_signal(signal, engine, out);
        }
        if !step.signals.is_empty()
            && *engine.run_timer() != self.run_timer
            && self.shared.is_live_tailing.load(Ordering::SeqCst)
        {
            self.run_timer = engine.run_timer().clone();
            out.push(Outgoing::OperationTimer(timer_data(engine)));
        }
    }

    /// Mid-fight the switch waits for combat to end, since loading a profile respawns the overlays.
    /// Outside live tailing nothing is sent or remembered.
    fn send_profile_context(&mut self, context: ProfileContext, out: &mut Vec<Outgoing>) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            self.profile_context.forget_sent();
        } else if self.shared.in_combat.load(Ordering::SeqCst) {
            self.deferred_profile_context = Some(context);
        } else {
            out.push(Outgoing::Command(ServiceCommand::AutoSwitchProfile { context }));
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Signal Arms
    // ─────────────────────────────────────────────────────────────────────────

    fn on_combat_started(&mut self, out: &mut Vec<Outgoing>) {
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
        if let Some(context) = self.deferred_profile_context.take() {
            self.send_profile_context(context, out);
        }
        out.push(Outgoing::Metrics(MetricsTrigger::CombatEnded));
        out.push(Outgoing::Session(SessionEvent::CombatEnded));
        out.push(Outgoing::Overlay(OverlayUpdate::CombatEnded));
    }

    fn on_player_initialized(&mut self, entity_id: i64, name: Name, out: &mut Vec<Outgoing>) {
        self.profile_context.set_character(name.as_str());
        // Emitted only for the local player, before the paired DisciplineChanged
        if self.local_player_id != Some(entity_id) {
            self.local_player_id = Some(entity_id);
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
            out.push(Outgoing::Command(ServiceCommand::ApplyAlacrityPreset));
            // Follows every AreaEntered and PlayerInitialized: one switch per zone-in at most
            if let Some(context) = self.profile_context.set_role(new_role) {
                self.send_profile_context(context, out);
            }
        }
    }

    fn set_in_conversation(&self, in_conversation: bool, out: &mut Vec<Outgoing>) {
        self.shared.auto_hide.set_in_conversation(in_conversation);
        out.push(Outgoing::Overlay(OverlayUpdate::AutoHideInputChanged));
    }

    fn on_area_entered(&mut self, area_id: i64, difficulty_id: i64, timestamp: GameTime, out: &mut Vec<Outgoing>) {
        self.profile_context.set_area(area_id, difficulty_id);
        let current = self.area_id;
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
        self.area_id = area_id;
        out.push(Outgoing::Session(SessionEvent::AreaChanged));
        // Definitions are already installed; notes and ratings follow async
        out.push(Outgoing::Command(ServiceCommand::AreaChanged(area_id)));
    }

    fn on_signal(&mut self, signal: &Signal, engine: &Engine, out: &mut Vec<Outgoing>) {
        // Always monitor so game_running state is accurate for stale detection.
        if !self.monitor_requested {
            self.monitor_requested = true;
            out.push(Outgoing::Command(ServiceCommand::StartProcessMonitor));
        }

        match signal {
            Signal::CombatStarted { .. } => self.on_combat_started(out),
            Signal::CombatEnded { .. } => self.on_combat_ended(out),
            Signal::PlayerInitialized { entity_id, name, .. } => self.on_player_initialized(*entity_id, *name, out),
            Signal::DisciplineChanged {
                entity_id,
                class_id,
                discipline_id,
                ..
            } => self.on_discipline_changed(*entity_id, *class_id, *discipline_id, out),
            Signal::EffectApplied { effect_id, target, .. }
                if *effect_id == CONVERSATION && self.local_player_id == Some(target.id) =>
            {
                self.set_in_conversation(true, out)
            }
            Signal::EffectRemoved { effect_id, target, .. }
                if *effect_id == CONVERSATION && self.local_player_id == Some(target.id) =>
            {
                self.set_in_conversation(false, out)
            }
            Signal::AreaEntered {
                area_id,
                difficulty_id,
                timestamp,
                ..
            } => self.on_area_entered(*area_id, difficulty_id.unwrap_or(0), *timestamp, out),
            Signal::BossEncounterDetected {
                definition_id,
                boss_name,
                ..
            } => {
                if let Some(def) = engine.boss_definition(definition_id)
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
            Signal::OperationTimerStart { entity_id, .. } => {
                info!(entity_id, "Operation timer start region crossed");
            }
            Signal::AbilityActivated {
                ability_id,
                ability_name,
                source,
                ..
            } if self.shared.is_overlay_active(OverlayType::AbilityCast) && self.local_player_id == Some(source.id) => {
                out.push(Outgoing::Overlay(OverlayUpdate::AbilityCast {
                    ability_id: *ability_id as u64,
                    name: ability_name.as_str().to_string(),
                }));
            }
            _ => {}
        }
    }
}

fn overlay_data(data: OverlayData) -> Outgoing {
    Outgoing::Overlay(OverlayUpdate::Data(data))
}

/// None for a log without an area yet (after a disconnect): its AreaEntered decides then
fn known_context(engine: &Engine) -> Option<ProfileContext> {
    let player = engine.player().filter(|_| engine.player_confirmed())?;
    let area = engine.area()?;
    let (instance, group_size) = instance_context(area.id, area.difficulty_id.unwrap_or(0));
    Some(ProfileContext {
        character: player.name.to_string(),
        instance,
        group_size,
        role: player.discipline?.role(),
    })
}
