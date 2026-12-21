use dioxus::prelude::*;

use super::ui::DataExplorerState;
use super::{DataExplorerStateStoreExt, UiSessionStateStoreExt};
use crate::types::{SessionEvent, Ui};

/// What the Data Explorer is showing: a pull the user picked, or the session as it plays
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Feed {
    #[default]
    Pinned,
    /// The latest finished pull; the next fight goes live
    Following,
    /// The fight in progress (no selected encounter)
    Live,
    /// The live fight just ended and is still being written as a pull; loaders hold off until it lands
    Settling,
}

impl Feed {
    pub fn is_following(self) -> bool {
        self != Feed::Pinned
    }

    pub fn is_live(self) -> bool {
        self == Feed::Live
    }
}

pub fn on_session(state: &mut DataExplorerState, event: SessionEvent, auto_live: bool) {
    match event {
        SessionEvent::CombatStarted if matches!(state.feed, Feed::Following | Feed::Settling) => {
            state.feed = Feed::Live;
            state.selected_encounter = None;
        }
        SessionEvent::CombatEnded if state.feed == Feed::Live => state.feed = Feed::Settling,
        // A new file invalidates old encounter indices
        SessionEvent::FileLoaded => {
            state.selected_encounter = None;
            state.selected_source = None;
            state.selected_source_id = None;
            state.feed = if auto_live { Feed::Following } else { Feed::Pinned };
        }
        _ => {}
    }
}

/// Writes only the fields that change: a write to the whole store would rerun every explorer loader
pub fn apply_session(ui: Ui, event: SessionEvent, auto_live: bool) {
    let before = ui.peek().data_explorer.clone();
    let mut after = before.clone();
    on_session(&mut after, event, auto_live);
    let de = ui.data_explorer();
    if after.feed != before.feed {
        de.feed().set(after.feed);
    }
    if after.selected_encounter != before.selected_encounter {
        de.selected_encounter().set(after.selected_encounter);
    }
    if after.selected_source != before.selected_source {
        de.selected_source().set(after.selected_source);
    }
    if after.selected_source_id != before.selected_source_id {
        de.selected_source_id().set(after.selected_source_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(feed: Feed, selected: Option<u32>) -> DataExplorerState {
        DataExplorerState {
            feed,
            selected_encounter: selected,
            ..Default::default()
        }
    }

    #[test]
    fn combat_start_while_following_goes_live() {
        for feed in [Feed::Following, Feed::Settling] {
            let mut s = state(feed, Some(3));
            on_session(&mut s, SessionEvent::CombatStarted, false);
            assert_eq!(s.feed, Feed::Live);
            assert_eq!(s.selected_encounter, None);
        }
    }

    #[test]
    fn combat_start_while_pinned_stays() {
        let mut s = state(Feed::Pinned, Some(3));
        on_session(&mut s, SessionEvent::CombatStarted, true);
        assert_eq!(s.feed, Feed::Pinned);
        assert_eq!(s.selected_encounter, Some(3));
    }

    #[test]
    fn combat_end_from_live_settles() {
        let mut s = state(Feed::Live, None);
        on_session(&mut s, SessionEvent::CombatEnded, false);
        assert_eq!(s.feed, Feed::Settling);
    }

    #[test]
    fn combat_end_while_following_stays() {
        let mut s = state(Feed::Following, Some(3));
        on_session(&mut s, SessionEvent::CombatEnded, false);
        assert_eq!(s.feed, Feed::Following);
        assert_eq!(s.selected_encounter, Some(3));
    }

    #[test]
    fn file_loaded_clears_selection_and_follows_auto_live() {
        for (auto_live, want) in [(true, Feed::Following), (false, Feed::Pinned)] {
            let mut s = state(Feed::Live, Some(3));
            s.selected_source = Some("Ana".into());
            s.selected_source_id = Some(7);
            on_session(&mut s, SessionEvent::FileLoaded, auto_live);
            assert_eq!(s.feed, want);
            assert_eq!(s.selected_encounter, None);
            assert_eq!(s.selected_source, None);
            assert_eq!(s.selected_source_id, None);
        }
    }
}
