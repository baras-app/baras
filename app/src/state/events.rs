use baras_types::events;
use dioxus::prelude::*;
use futures_util::StreamExt;
use wasm_bindgen::JsValue;

use super::config::Config;
use super::session::{OpTimer, Session};
use crate::api;
use crate::components::OverlayStatusSignals;
use crate::components::file_open::FileOpener;
use crate::types::{AppConfig, MainTab, SessionEvent, Ui, UpdateInfo};

enum BackendEvent {
    Session(SessionEvent),
    ActiveFile(String),
    SessionEnded,
    NewSession,
    SelectEncounter(u32),
    LogFilesChanged,
    Update(UpdateInfo),
    OpTimer(OpTimer),
    OverlayStatusChanged,
    Config(Box<AppConfig>),
}

/// The one listener for backend state events. Tauri callbacks run outside the Dioxus runtime,
/// so they only decode the payload and queue it; the queue is drained in order inside the
/// runtime, where the stores are written normally.
pub fn use_backend_events(
    session: Session,
    config: Config,
    overlay_status: OverlayStatusSignals,
    mut ui_state: Ui,
    opener: FileOpener,
) {
    let queue = use_coroutine(move |mut rx| async move {
        let mut active_file = session.active_file;
        if let Some(file) = api::get_active_file().await {
            active_file.set(file);
        }
        session.refresh().await;
        session.reload_log_files().await;
        overlay_status.refresh().await;
        while let Some(event) = rx.next().await {
            handle(event, session, config, overlay_status, &mut ui_state, opener).await;
        }
    });
    let tx = use_hook(|| queue.tx());

    on(&tx, events::SESSION_UPDATED, |p: SessionEvent| {
        // Before any later query can read a result cached under the old session
        api::invalidate_query_cache();
        BackendEvent::Session(p)
    });
    on(&tx, events::ACTIVE_FILE_CHANGED, BackendEvent::ActiveFile);
    on(&tx, events::SELECT_ENCOUNTER, |p: f64| {
        BackendEvent::SelectEncounter(p as u32)
    });
    on(&tx, events::UPDATE_AVAILABLE, BackendEvent::Update);
    on(&tx, events::OPERATION_TIMER_TICK, BackendEvent::OpTimer);
    on(&tx, events::CONFIG_CHANGED, |c: AppConfig| {
        BackendEvent::Config(Box::new(c))
    });
    on_bare(&tx, events::SESSION_ENDED, || BackendEvent::SessionEnded);
    on_bare(&tx, events::NEW_SESSION_STARTED, || BackendEvent::NewSession);
    on_bare(&tx, events::LOG_FILES_CHANGED, || BackendEvent::LogFilesChanged);
    on_bare(&tx, events::OVERLAY_STATUS_CHANGED, || {
        BackendEvent::OverlayStatusChanged
    });

    // Live sessions age (stale_session, session_end) without emitting anything
    use_future(move || async move {
        let mut info = session.info;
        loop {
            gloo_timers::future::TimeoutFuture::new(60_000).await;
            if *session.live_tailing.peek() {
                info.set(api::get_session_info().await);
            }
        }
    });
}

async fn handle(
    event: BackendEvent,
    mut session: Session,
    mut config: Config,
    overlay_status: OverlayStatusSignals,
    ui_state: &mut Ui,
    opener: FileOpener,
) {
    match event {
        BackendEvent::Session(kind) => {
            // `active-file-changed` fires before the parse starts, and a second open of the same
            // log during the parse is deduplicated without another event: clear the banner here
            if kind == SessionEvent::FileLoaded {
                opener.loaded(&session.active_file.peek());
            }
            let auto_live = config.value.peek().data_explorer_auto_live;
            super::feed::apply_session(*ui_state, kind, auto_live);
            *session.revision.write() += 1;
            session.refresh().await;
        }
        BackendEvent::ActiveFile(path) => session.active_file.set(path),
        BackendEvent::SessionEnded => session.ended.set(true),
        BackendEvent::NewSession => {
            ui_state.write().reset_session();
            session.ended.set(false);
        }
        // Fires after the file has loaded, so it lands after the new-session reset above.
        // The Data Explorer reads the selection from ui_state when it mounts on the tab switch.
        BackendEvent::SelectEncounter(id) => {
            let mut state = ui_state.write();
            state.data_explorer.selected_encounter = Some(id);
            state.data_explorer.feed = super::Feed::Pinned;
            state.active_tab = MainTab::DataExplorer;
        }
        BackendEvent::LogFilesChanged => session.reload_log_files().await,
        BackendEvent::Update(info) => session.update.set(Some(info)),
        BackendEvent::OpTimer(tick) => session.op_timer.set(tick),
        BackendEvent::OverlayStatusChanged => overlay_status.refresh().await,
        BackendEvent::Config(c) => config.value.set(*c),
    }
}

fn on<T: serde::de::DeserializeOwned + 'static>(
    tx: &UnboundedSender<BackendEvent>,
    name: &'static str,
    decode: impl Fn(T) -> BackendEvent + 'static,
) {
    let tx = tx.clone();
    api::use_tauri_payload(name, move |payload: T| {
        let _ = tx.unbounded_send(decode(payload));
    });
}

/// Events whose payload carries nothing
fn on_bare(tx: &UnboundedSender<BackendEvent>, name: &'static str, event: fn() -> BackendEvent) {
    let tx = tx.clone();
    api::use_tauri_event(name, move |_: JsValue| {
        let _ = tx.unbounded_send(event());
    });
}
