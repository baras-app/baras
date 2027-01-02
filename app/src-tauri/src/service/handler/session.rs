use jiff::ZonedDateTime;
use std::sync::atomic::Ordering;

use baras_core::history::{now_iso, start_ms};
use baras_engine::GameTime;
use baras_engine::fight::summary::FinishedFight;
use baras_types::Discipline;
use baras_types::history::ParselyUpload;

use crate::service::{CombatData, FightRecord, ServiceCommand, SessionInfo};

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Session Data
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn session_info(&self) -> Option<SessionInfo> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?;
        let session = session.read().await;

        let start_datetime = session.started();
        // Plain local timestamps: the frontend formats them in the user's clock setting
        let session_start = start_datetime.map(GameTime::iso);

        let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);

        let end_datetime = if !is_live {
            let modified = session.path().metadata().ok().and_then(|m| m.modified().ok());
            modified
                .and_then(|at| ZonedDateTime::try_from(at).ok())
                .map(|at| GameTime::from_log(at.datetime()))
        } else {
            None
        };

        let session_end = end_datetime.map(GameTime::iso);

        let duration_formatted = start_datetime.and_then(|start| {
            let end = if is_live {
                // Last log line timestamp, so duration freezes when the session goes stale
                session
                    .last_line_at()
                    .unwrap_or_else(|| GameTime::from_log(ZonedDateTime::now().datetime()))
            } else {
                end_datetime?
            };
            let duration = end - start;
            let total_mins = duration.as_mins();
            if total_mins < 60 {
                Some(format!("{}m", total_mins.max(1)))
            } else {
                let hours = total_mins / 60;
                let mins = total_mins % 60;
                if mins == 0 {
                    Some(format!("{}h", hours))
                } else {
                    Some(format!("{}h {}m", hours, mins))
                }
            }
        });

        // Live only: stale when the game is not running or the newest log is blank (SWTOR rotated to a
        // new empty file: logout / restart)
        let stale_session = if is_live {
            if !self.shared.game_running.load(Ordering::SeqCst) {
                true
            } else {
                self.shared.is_newest_log_empty().await
            }
        } else {
            false
        };

        let player = session.player().filter(|_| session.player_confirmed());
        let discipline = player.as_ref().and_then(|p| Discipline::from_name(p.discipline_name));
        let area_name = session.area().map(|area| area.name.to_string());

        Some(SessionInfo {
            player_name: player.as_ref().map(|p| p.name.to_string()),
            player_class: player.as_ref().map(|p| p.class_name.to_string()),
            player_discipline: player.as_ref().map(|p| p.discipline_name.to_string()),
            class_icon: discipline.map(|d| d.icon_name().to_string()),
            role_icon: discipline.map(|d| d.role().icon_name().to_string()),
            area_name: area_name.filter(|name| !name.is_empty()),
            in_combat: self.shared.in_combat.load(Ordering::SeqCst),
            encounter_count: session.latest_fight().map_or(0, |fight| fight.fight_id() as usize + 1),
            session_start,
            session_end,
            duration_formatted,
            stale_session,
            character_mismatch: session.character_mismatch(),
            missing_area: session.missing_area(),
            area_resume_pending: session.missing_area() && session.area_resume_pending(),
        })
    }

    pub async fn current_combat_data(&self) -> Option<CombatData> {
        crate::service::calculate_combat_data(&self.shared).await
    }

    /// Until the next fight starts, `None` for the newest. Nothing changes in combat, or with the setting off
    pub async fn show_fight_on_overlays(&self, fight: Option<u64>) {
        if crate::service::combat_data::pick_fight(&self.shared, fight).await {
            let _ = self.send(ServiceCommand::RefreshCombatData);
        }
    }

    pub async fn encounter_history(&self) -> Vec<FightRecord> {
        self.shared
            .read_session(|session| {
                let record = |fight: &FinishedFight| FightRecord {
                    parsely_link: self.shared.parsely_link(session, fight),
                    fight: fight.clone(),
                };
                session.fights().iter().map(record).collect()
            })
            .await
            .unwrap_or_default()
    }

    /// Stored in `library.json` by the fight's start, so a re-parse cannot lose it. False without such a fight
    pub async fn set_encounter_parsely_link(&self, encounter_id: u64, link: String, visibility: u8) -> bool {
        let key = self.shared.read_session(|session| {
            let filename = session.path().file_name()?.to_str()?.to_string();
            Some((filename, start_ms(session.finished_fight(encounter_id)?)))
        });
        let Some((filename, start_ms)) = key.await.flatten() else {
            return false;
        };
        let upload = ParselyUpload {
            link,
            uploaded_at: now_iso(),
            source_len: None,
            visibility,
        };
        self.edit_library_meta(|m| m.set_pull_parsely(&filename, start_ms, upload));
        true
    }
}
