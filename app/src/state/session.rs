use baras_types::FolderProblem;
use dioxus::prelude::*;

use crate::api::{self, BossNotesInfo};
use crate::types::{LogFileInfo, SessionInfo, UpdateInfo};

/// `operation-timer-tick` payload
#[derive(Clone, PartialEq, Default, serde::Deserialize)]
pub struct OpTimer {
    pub elapsed_secs: u64,
    pub is_running: bool,
    pub operation_name: Option<String>,
}

/// The UI's copy of the backend session. Root-owned: the file opener's `spawn_forever` task writes it.
#[derive(Clone, Copy)]
pub struct Session {
    pub info: Signal<Option<SessionInfo>>,
    pub watching: Signal<bool>,
    pub folder_problem: Signal<Option<FolderProblem>>,
    pub live_tailing: Signal<bool>,
    pub active_file: Signal<String>,
    pub ended: Signal<bool>,
    pub area_bosses: Signal<Vec<BossNotesInfo>>,
    pub op_timer: Signal<OpTimer>,
    pub update: Signal<Option<UpdateInfo>>,
    /// None until the first load
    pub log_files: Signal<Option<Vec<LogFileInfo>>>,
    /// Bumped on every `session-updated`, for views that refetch on any session change
    pub revision: Signal<u32>,
}

pub fn use_session_provider() -> Session {
    use_context_provider(|| {
        fn root<T: 'static>(value: T) -> Signal<T> {
            Signal::new_in_scope(value, ScopeId::ROOT)
        }
        Session {
            info: root(None),
            watching: root(false),
            folder_problem: root(None),
            live_tailing: root(true),
            active_file: root(String::new()),
            ended: root(false),
            area_bosses: root(Vec::new()),
            op_timer: root(OpTimer::default()),
            update: root(None),
            log_files: root(None),
            revision: root(0),
        }
    })
}

pub fn use_session() -> Session {
    use_context()
}

impl Session {
    /// Not the log that is being played
    pub fn is_historical(self) -> bool {
        let is_stale = || self.info.read().as_ref().is_some_and(|info| info.stale_session);
        !(self.live_tailing)() || (self.ended)() || is_stale()
    }

    /// Everything a `session-updated` can change
    pub async fn refresh(mut self) {
        let info = api::get_session_info().await;
        let watching = api::get_watching_status().await;
        let problem = api::get_folder_problem().await;
        let tailing = api::is_live_tailing().await;
        if info.as_ref().is_some_and(|i| i.player_name.is_some()) {
            self.ended.set(false);
        }
        self.info.set(info);
        self.watching.set(watching);
        if *self.folder_problem.peek() != problem {
            self.folder_problem.set(problem);
        }
        self.live_tailing.set(tailing);
        self.area_bosses.set(api::get_area_bosses_for_notes().await);
    }

    /// A failed read keeps the list already shown
    pub async fn reload_log_files(mut self) {
        let files = api::get_log_files().await;
        if files.is_some() || self.log_files.peek().is_none() {
            self.log_files.set(Some(files.unwrap_or_default()));
        }
    }
}
