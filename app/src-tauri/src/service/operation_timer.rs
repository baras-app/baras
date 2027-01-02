use super::{CombatService, OverlayUpdate};
use crate::mailbox;
use baras_engine::{Engine, GameTime, RunTimer};
use baras_overlay::OperationTimerData;
use baras_types::events;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

/// The engine's own time only gets to now with the next line after a log was opened
fn now(engine: &Engine) -> GameTime {
    let wall = GameTime::from_log(jiff::ZonedDateTime::now().datetime());
    engine.now().map_or(wall, |now| now.max(wall))
}

fn timer_data(engine: &Engine) -> OperationTimerData {
    let timer = engine.run_timer();
    OperationTimerData {
        elapsed_secs: timer.elapsed_ms(now(engine)) as u64 / 1000,
        is_running: timer.is_running(),
        operation_name: timer.name().map(str::to_string),
    }
}

fn send(data: OperationTimerData, app_handle: &AppHandle, overlay_tx: &mailbox::Sender<OverlayUpdate>) {
    let _ = app_handle.emit(
        events::OPERATION_TIMER_TICK,
        serde_json::json!({
            "elapsed_secs": data.elapsed_secs,
            "is_running": data.is_running,
            "operation_name": data.operation_name,
        }),
    );
    overlay_tx.send(OverlayUpdate::OperationTimerUpdated(data));
}

impl CombatService {
    /// Zero for a log that is not live
    pub(super) async fn show_operation_timer(&mut self) {
        let mut data = OperationTimerData::default();
        if self.shared.is_live_tailing.load(Ordering::SeqCst)
            && let Some(session) = self.shared.session.read().await.as_ref()
        {
            data = timer_data(&*session.read().await);
        }
        if data != self.shown_operation_timer {
            self.shown_operation_timer = data.clone();
            send(data, &self.app_handle, &self.overlay_tx);
        }
    }

    pub(super) async fn change_operation_timer(&mut self, change: impl FnOnce(&mut RunTimer, GameTime)) {
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            return;
        }
        if let Some(session) = self.shared.session.read().await.as_ref() {
            let mut session = session.write().await;
            let now = now(&session);
            change(session.run_timer_mut(), now);
        }
        self.show_operation_timer().await;
    }

    /// Of the live log open until now, for the one opened next
    pub(super) async fn timer_to_go_on(&self) -> Option<RunTimer> {
        let session = self.shared.session.read().await;
        let session = session.as_ref()?.read().await;
        session.is_live().then(|| session.run_timer().clone())
    }
}
