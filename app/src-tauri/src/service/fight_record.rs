use baras_core::history::start_ms;
use baras_engine::encounter::summary::FinishedFight;
use serde::Serialize;

use super::LiveSession;
use crate::state::{MutexExt, SharedState};

/// A finished fight with what the user did with it
#[derive(Debug, Clone, Serialize)]
pub struct FightRecord {
    #[serde(flatten)]
    pub fight: FinishedFight,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parsely_link: Option<String>,
}

impl SharedState {
    /// Of the fight's own upload
    pub(super) fn parsely_link(&self, session: &LiveSession, fight: &FinishedFight) -> Option<String> {
        let filename = session.path().file_name()?.to_str()?;
        let meta = self.library_meta.locked();
        meta.pull_parsely_link(filename, start_ms(fight)).map(str::to_string)
    }
}
