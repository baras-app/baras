use crate::service::ServiceCommand;
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Raid Registry Operations
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn swap_raid_slots(&self, slot_a: u8, slot_b: u8) {
        self.shared.raid_registry.locked().swap_slots(slot_a, slot_b);
        self.refresh_raid_frames().await;
    }

    pub async fn remove_raid_slot(&self, slot: u8) {
        self.shared.raid_registry.locked().remove_slot(slot);
        self.refresh_raid_frames().await;
    }

    /// Names identify; health only supports.
    pub async fn raid_detection_candidates(&self) -> Vec<baras_raid_ocr::raid_detect::PlayerCandidate> {
        crate::service::raid_detection::raid_detection_candidates(&self.shared).await
    }

    pub async fn apply_raid_detection(
        &self,
        assignments: Vec<baras_raid_ocr::raid_detect::RowAssignment>,
        ambiguous_rows: &[u8],
    ) -> usize {
        let remaining = {
            let mut registry = self.shared.raid_registry.locked();
            // The screen is the authority: players the pass did not re-confirm are evicted first. An
            // ambiguous row is the exception: absence of a verdict is not evidence of absence, so its
            // occupant is the tiebreak.
            let mut confirmed: Vec<i64> = assignments.iter().map(|a| a.entity_id).collect();
            confirmed.extend(
                ambiguous_rows
                    .iter()
                    .filter_map(|&row| registry.get_player(row).map(|p| p.entity_id)),
            );
            registry.retain_players(&confirmed);
            registry.assign_slots(
                assignments
                    .into_iter()
                    .filter_map(|a| u8::try_from(a.row).ok().map(|row| (row, a.entity_id, a.name))),
            );
            registry.provisional_len()
        };
        self.refresh_raid_frames().await;
        remaining
    }

    pub async fn apply_provisional_raid_detection(&self, assignments: Vec<(u8, String)>) -> (usize, usize) {
        let counts = {
            let mut registry = self.shared.raid_registry.locked();
            registry.assign_provisional_slots(assignments);
            (registry.provisional_len(), registry.registered_len())
        };
        // New provisionals are the other half of the pairing: match them against
        // players already on the roster.
        if counts.0 > 0 {
            self.shared
                .roster_changed
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.refresh_raid_frames().await;
        counts
    }

    pub async fn set_ambiguous_slots(&self, slots: Vec<u8>) {
        self.shared.raid_registry.locked().set_ambiguous_slots(slots);
        self.refresh_raid_frames().await;
    }

    pub async fn clear_raid_registry(&self) {
        self.shared.raid_registry.locked().clear();
        self.refresh_raid_frames().await;
    }

    pub async fn refresh_raid_frames(&self) {
        let _ = self.cmd_tx.send(ServiceCommand::RefreshRaidFrames);
    }
}
