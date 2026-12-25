use super::operation_timer;
use super::{MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent};
use crate::mailbox;
use crate::state::SharedState;
use baras_overlay::{OperationTimerData, OverlayData};
use std::mem::discriminant;
use std::sync::Arc;
use tauri::AppHandle;
use tokio::sync::mpsc;

/// What the app tells its other parts about a step. Collected while the session is locked, sent after.
pub(super) enum Outgoing {
    Metrics(MetricsTrigger),
    Session(SessionEvent),
    Overlay(OverlayUpdate),
    Command(ServiceCommand),
    OperationTimer(OperationTimerData),
}

/// For lines from before the log was opened: leaves the last of each command, the last notes and one timer tick
pub(super) fn keep_lasting(messages: &mut Vec<Outgoing>) {
    let mut seen = Vec::new();
    messages.reverse();
    messages.retain(|message| {
        let command = match message {
            Outgoing::Command(command) => Some(discriminant(command)),
            Outgoing::Overlay(OverlayUpdate::Data(OverlayData::Notes(_))) | Outgoing::OperationTimer(_) => None,
            Outgoing::Metrics(_) | Outgoing::Session(_) | Outgoing::Overlay(_) => return false,
        };
        let kind = (discriminant(message), command);
        let first = !seen.contains(&kind);
        if first {
            seen.push(kind);
        }
        first
    });
    messages.reverse();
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
                Outgoing::OperationTimer(data) => {
                    operation_timer::send(data, &self.app_handle, &self.overlay_tx);
                }
            }
        }
    }
}
