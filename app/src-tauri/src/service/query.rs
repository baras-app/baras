//! Point the query context at an encounter, and the explorer queries that also
//! need the encounter's summary

use baras_core::context::ParsingSession;
use baras_core::encounter::PhaseType;
use baras_core::game_data::{Discipline, is_pvp_area};
use baras_core::query::{PlayerDeath, QueryContextGuard, RaidOverviewRow, RecapPull, ReplayData, TimeRange};
use baras_core::{EncounterSummary, SessionCache};

use super::ServiceHandle;
use super::player_icons::{enrich_overview, icons_by_name, live_icons_by_name};

impl ServiceHandle {
    /// Register the encounter's events (its parquet file, or the live buffer when
    /// `encounter_idx` is None) and hold them for the query run on the guard.
    pub(crate) async fn register_encounter(&self, encounter_idx: Option<u32>) -> Result<QueryContextGuard<'_>, String> {
        Ok(self.register_encounter_with(encounter_idx, |_| ()).await?.0)
    }

    /// `register_encounter`, plus what `pick` copies out of the session under the same lock
    async fn register_encounter_with<T>(
        &self,
        encounter_idx: Option<u32>,
        pick: impl FnOnce(&ParsingSession) -> T,
    ) -> Result<(QueryContextGuard<'_>, T), String> {
        let session_guard = self.shared.session.read().await;
        let session = session_guard.as_ref().ok_or("No active session")?;
        let session = session.read().await;
        let picked = pick(&session);
        let ctx = if let Some(idx) = encounter_idx {
            let dir = session.encounters_dir().ok_or("No encounters directory")?;
            let path = dir.join(baras_core::storage::encounter_filename(idx));
            if !path.exists() {
                return Err(format!("Encounter file not found: {:?}", path));
            }
            self.shared.query_context.register_parquet(&path).await?
        } else {
            let writer = session.encounter_writer().ok_or("No live encounter buffer")?;
            self.shared.query_context.register_live(writer).await?
        };
        Ok((ctx, picked))
    }

    /// Aggregated stats per player, with each player's discipline at the time
    /// (finished pull) or now (live)
    pub async fn query_raid_overview(
        &self,
        encounter_idx: Option<u32>,
        time_range: Option<TimeRange>,
        duration_secs: Option<f32>,
    ) -> Result<Vec<RaidOverviewRow>, String> {
        let (ctx, (is_pvp, icons)) = self
            .register_encounter_with(encounter_idx, |session| match encounter_idx {
                Some(idx) => session
                    .summary(idx)
                    .map(|s| (s.encounter_type == PhaseType::PvP, icons_by_name(s)))
                    .unwrap_or_default(),
                None => session
                    .session_cache
                    .as_ref()
                    .map(|cache| (live_is_pvp(cache), live_icons_by_name(cache)))
                    .unwrap_or_default(),
            })
            .await?;

        let mut results = ctx
            .query()
            .query_raid_overview(time_range.as_ref(), duration_secs, is_pvp)
            .await?;
        enrich_overview(&mut results, &icons);
        Ok(results)
    }

    /// Player deaths, with PvP friend/enemy classification and /stuck verdicts
    pub async fn query_player_deaths(&self, encounter_idx: Option<u32>) -> Result<Vec<PlayerDeath>, String> {
        // Finished pulls only: a live one never reads a death as a /stuck
        let (ctx, (is_pvp, pull)) = self
            .register_encounter_with(encounter_idx, |session| match encounter_idx {
                Some(idx) => session
                    .summary(idx)
                    .map(|s| (s.encounter_type == PhaseType::PvP, Some(recap_pull(s))))
                    .unwrap_or_default(),
                None => (session.session_cache.as_ref().is_some_and(live_is_pvp), None),
            })
            .await?;

        let mut deaths = ctx.query().query_player_deaths(is_pvp).await?;
        if !is_pvp && let Some(pull) = pull {
            let asked: Vec<(&str, f32)> = deaths.iter().map(|d| (d.name.as_str(), d.death_time_secs)).collect();
            let verdicts = ctx.query().query_killing_blows(&asked, pull).await?;
            for (d, (_, stuck)) in deaths.iter_mut().zip(verdicts) {
                d.stuck = stuck;
            }
        }
        Ok(deaths)
    }

    /// A death recap for one player death; a live pull has no summary yet, so
    /// its deaths never read as a /stuck
    pub async fn query_death_recap(
        &self,
        encounter_idx: Option<u32>,
        player_name: String,
        death_time_secs: f32,
    ) -> Result<baras_types::DeathRecap, String> {
        let pull = match encounter_idx {
            Some(idx) => self
                .shared
                .read_session(|s| s.summary(idx).map(recap_pull))
                .await
                .flatten()
                .unwrap_or_default(),
            None => RecapPull::default(),
        };
        self.register_encounter(encounter_idx)
            .await?
            .query()
            .query_death_recap(&player_name, death_time_secs, pull)
            .await
    }

    /// Movement, casts and effects of the whole fight (Replay tab), with each
    /// player's icons from the encounter's summary.
    pub async fn query_replay(&self, encounter_idx: Option<u32>) -> Result<ReplayData, String> {
        // Guard dropped before the session lock below is taken
        let mut data = self.register_encounter(encounter_idx).await?.query().replay().await?;
        self.shared
            .read_session(|session| {
                if let Some(summary) = encounter_idx.and_then(|idx| session.summary(idx)) {
                    apply_replay_icons(&mut data, summary);
                }
            })
            .await
            .ok_or("No active session")?;
        Ok(data)
    }
}

/// Whether the last fight of the live session was in a PvP area
fn live_is_pvp(cache: &SessionCache) -> bool {
    cache
        .last_combat_encounter()
        .and_then(|e| e.ident.area_id)
        .is_some_and(is_pvp_area)
}

/// Each player's discipline, icons and side, from the encounter's summary
pub(super) fn apply_replay_icons(data: &mut ReplayData, summary: &EncounterSummary) {
    for entity in &mut data.entities {
        if let Some(pm) = summary.player_metrics.iter().find(|pm| pm.name == entity.name) {
            entity.discipline_id = pm.discipline.map(Discipline::guid);
            entity.class_icon = pm.class_icon.clone();
            entity.role_icon = pm.role_icon.clone();
            entity.faction = pm.pvp_faction;
        }
    }
}

/// A finished pull, as the death verdicts read it
pub(super) fn recap_pull(summary: &EncounterSummary) -> RecapPull {
    RecapPull {
        end: Some(summary.duration_seconds as f32),
        raid_size: summary.raid_size,
        unexplained_deaths_are_stuck: summary.unexplained_deaths_are_stuck,
    }
}
