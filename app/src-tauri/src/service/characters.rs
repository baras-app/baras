use std::collections::HashMap;

use baras_core::characters::CharacterStore;
use baras_core::history::history_file_name;
use baras_types::characters::{CharacterRecord, CharacterRoster, ManualLock};

use super::handler::ServiceHandle;
use crate::state::MutexExt;

impl ServiceHandle {
    pub async fn character_roster(&self) -> CharacterRoster {
        let catalog = self.area_catalog();
        let shared = self.shared.clone();
        // Newest event per log, so a character's last session counts even
        // when that log recorded no pulls
        let last_events: HashMap<String, i64> = self
            .shared
            .logs
            .read()
            .await
            .folder
            .logs()
            .iter()
            .map(|log| {
                let last_event = log.contents.as_ref().and_then(|contents| contents.last_event_at);
                let t = last_event.unwrap_or(log.started_at);
                // Keyed like the pull index: by history file name
                (history_file_name(log.file_name()), t.and_utc().timestamp_millis())
            })
            .collect();
        self.with_pull_index(move |index| {
            let mut store = shared.character_store.locked();
            let meta = shared.library_meta.locked();
            let roster = baras_core::characters::roster(index, &store, &catalog, &meta, &last_events);
            if store.keep_ratings(&roster.rows)
                && let Err(e) = store.save()
            {
                tracing::warn!(error = %e, "Failed to save characters.json");
            }
            roster
        })
        .await
        .unwrap_or_default()
    }

    /// False when the file could not be written.
    fn edit_characters(&self, edit: impl FnOnce(&mut CharacterStore)) -> bool {
        let mut store = self.shared.character_store.locked();
        edit(&mut store);
        match store.save() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to save characters.json");
                false
            }
        }
    }

    /// Returns the stored key; None for a blank name or a failed write.
    pub fn save_character(&self, record: CharacterRecord, previous_key: Option<String>) -> Option<String> {
        let mut key = None;
        self.edit_characters(|s| key = s.upsert(record, previous_key.as_deref()))
            .then_some(key)
            .flatten()
    }

    pub fn delete_character(&self, key: &str) -> bool {
        self.edit_characters(|s| s.remove(key))
    }

    pub fn restore_character(&self, key: &str) -> bool {
        self.edit_characters(|s| {
            s.restore(key);
        })
    }

    pub fn toggle_geared(&self, key: &str, name: &str) -> bool {
        self.edit_characters(|s| s.toggle_geared(key, name))
    }

    pub fn set_conquest(&self, key: &str, done: bool) -> bool {
        let now_ms = chrono::Utc::now().timestamp_millis();
        self.edit_characters(|s| s.set_conquest(key, done, now_ms))
    }

    pub fn lockout_reset_hour(&self) -> u8 {
        self.shared.character_store.locked().reset_hour_utc
    }

    pub fn set_lockout_reset_hour(&self, hour: u8) -> bool {
        self.edit_characters(|s| s.set_reset_hour(hour))
    }

    pub fn add_manual_lock(&self, key: &str, lock: ManualLock) -> bool {
        self.edit_characters(|s| s.add_manual_lock(key, lock))
    }

    pub fn clear_manual_lock(&self, key: &str, operation: &str, tier: &str) -> bool {
        self.edit_characters(|s| s.clear_manual_lock(key, operation, tier))
    }
}
