//! Session data of the open log

use std::sync::atomic::Ordering;

use baras_core::EncounterSummary;
use baras_core::context::resolve;
use baras_core::encounter::EncounterState;
use baras_core::game_data::Discipline;
use baras_core::history::{now_iso, start_ms_of};
use baras_types::history::ParselyUpload;

use crate::service::{CombatData, SessionInfo};

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Session Data
    // ─────────────────────────────────────────────────────────────────────────

    /// Get current session info
    pub async fn session_info(&self) -> Option<SessionInfo> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref()?;
        let session = session.read().await;
        let cache = session.session_cache.as_ref()?;

        // Extract session start time from active file name
        let start_datetime = session.active_file.as_ref().and_then(|path| {
            let filename = path.file_name()?.to_str()?;
            let (_, datetime) = baras_core::context::parse_log_filename(filename)?;
            Some(datetime)
        });
        // Plain local timestamps: the frontend formats them in the user's clock setting
        const ISO: &str = "%Y-%m-%dT%H:%M:%S";
        let session_start = start_datetime.map(|dt| dt.format(ISO).to_string());

        // Calculate end time (historical only) and duration (always)
        let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);

        // For historical sessions, find the end time
        let end_naive = if !is_live {
            // Try to get end time from last encounter (ISO 8601 format)
            let last_end_time = cache
                .encounter_history
                .summaries()
                .iter()
                .rev()
                .find_map(|s| s.end_time.as_ref())
                .and_then(|iso| chrono::NaiveDateTime::parse_from_str(iso, "%+").ok());

            // Fallback to file modification time if no encounters
            last_end_time.or_else(|| {
                session.active_file.as_ref().and_then(|path| {
                    path.metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .map(|st| chrono::DateTime::<chrono::Local>::from(st).naive_local())
                })
            })
        } else {
            None
        };

        let session_end = end_naive.map(|dt| dt.format(ISO).to_string());

        // Always compute duration: for live sessions use last log event time, for historical use end time
        let duration_formatted = start_datetime.and_then(|start| {
            let end = if is_live {
                // Use the last log line timestamp so duration freezes when session goes stale
                session
                    .last_event_time
                    .unwrap_or_else(|| chrono::Local::now().naive_local())
            } else {
                end_naive?
            };
            let duration = end.signed_duration_since(start);
            let total_mins = duration.num_minutes();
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

        // Check if this is a stale session. Only relevant for live-tailing mode —
        // historical sessions are inherently "not live".
        // A live session is stale if:
        //   1. The game process is not running, OR
        //   2. The newest log file in the directory is blank (SWTOR rotated to
        //      a new empty file, meaning the player logged out / restarted)
        let stale_session = if is_live {
            if !self.shared.game_running.load(Ordering::SeqCst) {
                true
            } else {
                let index = self.shared.directory_index.read().await;
                index.newest_file().map(|f| f.is_empty).unwrap_or(false)
            }
        } else {
            false
        };

        // Look up discipline icons from the player's discipline name
        let discipline_enum = if cache.player_initialized {
            Discipline::from_name(&cache.player.discipline_name)
        } else {
            None
        };

        Some(SessionInfo {
            player_name: if cache.player_initialized {
                Some(resolve(cache.player.name).to_string())
            } else {
                None
            },
            player_class: if cache.player_initialized {
                Some(cache.player.class_name.clone())
            } else {
                None
            },
            player_discipline: if cache.player_initialized {
                Some(cache.player.discipline_name.clone())
            } else {
                None
            },
            class_icon: discipline_enum.map(|d| d.icon_name().to_string()),
            role_icon: discipline_enum.map(|d| d.role().icon_name().to_string()),
            area_name: if !cache.current_area.area_name.is_empty() {
                Some(cache.current_area.area_name.clone())
            } else {
                None
            },
            in_combat: self.shared.in_combat.load(Ordering::SeqCst),
            encounter_count: cache
                .encounters()
                .filter(|e| e.lifecycle.state != EncounterState::NotStarted)
                .map(|e| e.id + 1)
                .max()
                .unwrap_or(0) as usize,
            session_start,
            session_end,
            duration_formatted,
            stale_session,
            character_mismatch: cache.character_mismatch,
            missing_area: cache.missing_area,
            area_resume_pending: cache.missing_area && session.area_resume_pending(),
        })
    }

    /// Get current combat data (unified for all overlays)
    pub async fn current_combat_data(&self) -> Option<CombatData> {
        crate::service::calculate_combat_data(&self.shared).await
    }

    /// Get encounter history for the current log file
    pub async fn encounter_history(&self) -> Vec<EncounterSummary> {
        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return Vec::new();
        };
        let session = session.read().await;
        let Some(cache) = session.session_cache.as_ref() else {
            return Vec::new();
        };

        cache.encounter_history.summaries().to_vec()
    }

    /// Set the Parsely link for a specific encounter: on the live summary (so
    /// the Data Explorer shows it now) and in `library.json` keyed by the
    /// pull's stable start time (so a re-parse cannot lose it).
    pub async fn set_encounter_parsely_link(&self, encounter_id: u64, link: String, visibility: u8) -> bool {
        let session_guard = self.shared.session.read().await;
        let Some(session) = session_guard.as_ref() else {
            return false;
        };
        let mut session = session.write().await;
        let filename = session
            .active_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|f| f.to_str())
            .map(str::to_string);
        let Some(cache) = session.session_cache.as_mut() else {
            return false;
        };

        let start_ms = cache
            .encounter_history
            .summaries()
            .iter()
            .find(|s| s.encounter_id == encounter_id)
            .and_then(|s| s.start_time.as_deref())
            .and_then(start_ms_of);
        let updated = cache.encounter_history.set_parsely_link(encounter_id, link.clone());
        if updated && let (Some(filename), Some(start_ms)) = (filename, start_ms) {
            let upload = ParselyUpload {
                link,
                uploaded_at: now_iso(),
                source_len: None,
                visibility,
            };
            self.edit_library_meta(|m| m.set_pull_parsely(&filename, start_ms, upload));
        }
        updated
    }
}
