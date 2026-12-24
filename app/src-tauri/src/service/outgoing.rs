use super::operation_timer::emit_tick;
use super::{MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent};
use crate::mailbox;
use crate::state::SharedState;
use std::sync::Arc;
use tauri::AppHandle;
use tokio::sync::mpsc;

/// What the app tells its other parts about a step. Collected while the session is locked, sent after.
pub(super) enum Outgoing {
    Metrics(MetricsTrigger),
    Session(SessionEvent),
    Overlay(OverlayUpdate),
    Command(ServiceCommand),
    OperationTimerTick,
}

pub(super) struct Outbox {
    pub shared: Arc<SharedState>,
    pub trigger_tx: mpsc::Sender<MetricsTrigger>,
    pub session_event_tx: mpsc::UnboundedSender<SessionEvent>,
    pub overlay_tx: mailbox::Sender<OverlayUpdate>,
    pub cmd_tx: mpsc::UnboundedSender<ServiceCommand>,
    pub app_handle: AppHandle,
}

impl Outbox {
    pub fn send(&self, messages: Vec<Outgoing>) {
        for message in messages {
            match message {
                Outgoing::Metrics(trigger) => {
                    let _ = self.trigger_tx.try_send(trigger);
                }
                Outgoing::Session(event) => {
                    let _ = self.session_event_tx.send(event);
                }
                Outgoing::Overlay(update) => self.overlay_tx.send(update),
                Outgoing::Command(command) => {
                    let _ = self.cmd_tx.send(command);
                }
                Outgoing::OperationTimerTick => {
                    emit_tick(&self.shared.operation_timer, &self.app_handle, &self.overlay_tx);
                }
            }
        }
    }
}
