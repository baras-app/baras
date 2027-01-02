use crate::service::ServiceCommand;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Notes
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn get_current_notes(&self) -> Option<baras_overlay::NotesData> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?;
        let session = session.read().await;
        crate::service::definitions::first_boss_notes(session.bosses())
    }

    pub async fn get_area_bosses_for_notes(&self) -> Vec<crate::commands::BossNotesInfo> {
        let bosses = self.shared.read_session(|session| {
            let info = |boss: &baras_engine::dsl::LoadedBoss| crate::commands::BossNotesInfo {
                id: boss.id.clone(),
                name: boss.name.clone(),
                has_notes: boss.notes.as_ref().is_some_and(|n| !n.is_empty()),
            };
            session.bosses().iter().map(info).collect()
        });
        bosses.await.unwrap_or_default()
    }

    pub async fn select_boss_notes(&self, boss_id: &str) -> Result<(), String> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let definitions = session.bosses();

        let boss = definitions
            .iter()
            .find(|b| b.id == boss_id)
            .ok_or_else(|| format!("Boss '{}' not found", boss_id))?;

        // Even if empty, to allow clearing
        let notes_data = baras_overlay::NotesData {
            text: boss.notes.clone().unwrap_or_default(),
            boss_name: boss.name.clone(),
        };

        let _ = self.cmd_tx.send(ServiceCommand::SendNotesToOverlay(notes_data));

        Ok(())
    }
}
