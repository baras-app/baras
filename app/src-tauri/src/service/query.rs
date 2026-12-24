use baras_core::encounter::PhaseType;
use baras_core::game_data::{Discipline, is_pvp_area};
use baras_core::query::{
    LiveSnapshot, PlayerDeath, QueryContextGuard, RaidOverviewRow, RecapPull, ReplayData, TimeRange,
};
use baras_core::storage::{FinishedPull, encounter_filename};
use baras_core::{EncounterSummary, SessionCache};
use std::path::PathBuf;
use std::sync::Arc;

use super::player_icons::{enrich_overview, icons_by_name, live_icons_by_name};
use super::{LiveSession, ServiceHandle};

enum Rows {
    Live(LiveSnapshot),
    /// Its file may be there already, but half written
    Unwritten(Arc<FinishedPull>),
    File(PathBuf),
}

impl Rows {
    fn of(session: &LiveSession, encounter_idx: Option<u32>) -> Self {
        let Some(idx) = encounter_idx else {
            return Self::Live(session.live_rows());
        };
        match session.unwritten_pull(idx) {
            Some(pull) => Self::Unwritten(pull),
            None => Self::File(session.encounters_dir().join(encounter_filename(idx))),
        }
    }
}

impl ServiceHandle {
    /// The live buffer when `encounter_idx` is None; held for the query run on the guard.
    pub(crate) async fn register_encounter(&self, encounter_idx: Option<u32>) -> Result<QueryContextGuard<'_>, String> {
        Ok(self.register_encounter_with(encounter_idx, |_| ()).await?.0)
    }

    async fn register_encounter_with<T>(
        &self,
        encounter_idx: Option<u32>,
        pick: impl FnOnce(&LiveSession) -> T,
    ) -> Result<(QueryContextGuard<'_>, T), String> {
        // The session is free again before the wait for another query: the log loop needs it every round
        let (picked, rows) = self
            .shared
            .read_session(|session| (pick(session), Rows::of(session, encounter_idx)))
            .await
            .ok_or("No active session")?;
        let context = &self.shared.query_context;
        let ctx = match rows {
            Rows::Live(rows) => context.register_live_rows(rows).await?,
            Rows::Unwritten(pull) => context.register_pull(&pull).await?,
            Rows::File(path) if path.exists() => context.register_parquet(&path).await?,
            Rows::File(path) => return Err(format!("Encounter file not found: {path:?}")),
        };
        Ok((ctx, picked))
    }

    /// Each player's discipline at the time (finished pull) or now (live)
    pub async fn query_raid_overview(
        &self,
        encounter_idx: Option<u32>,
        time_range: Option<TimeRange>,
        duration_secs: Option<f32>,
    ) -> Result<Vec<RaidOverviewRow>, String> {
        let (ctx, (is_pvp, icons)) = self
            .register_encounter_with(encounter_idx, |session| match encounter_idx {
                Some(idx) => session
                    .finished_fight(idx.into())
                    .map(|s| (s.encounter_type == PhaseType::PvP, icons_by_name(s)))
                    .unwrap_or_default(),
                None => (live_is_pvp(session.cache()), live_icons_by_name(session.cache())),
            })
            .await?;

        let mut results = ctx
            .query()
            .query_raid_overview(time_range.as_ref(), duration_secs, is_pvp)
            .await?;
        enrich_overview(&mut results, &icons);
        Ok(results)
    }

    pub async fn query_player_deaths(&self, encounter_idx: Option<u32>) -> Result<Vec<PlayerDeath>, String> {
        // Finished pulls only: a live one never reads a death as a /stuck
        let (ctx, (is_pvp, pull)) = self
            .register_encounter_with(encounter_idx, |session| match encounter_idx {
                Some(idx) => session
                    .finished_fight(idx.into())
                    .map(|s| (s.encounter_type == PhaseType::PvP, Some(recap_pull(s))))
                    .unwrap_or_default(),
                None => (live_is_pvp(session.cache()), None),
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

    /// A live pull has no summary yet, so its deaths never read as a /stuck
    pub async fn query_death_recap(
        &self,
        encounter_idx: Option<u32>,
        player_name: String,
        death_time_secs: f32,
    ) -> Result<baras_types::DeathRecap, String> {
        let pull = match encounter_idx {
            Some(idx) => self
                .shared
                .read_session(|s| s.finished_fight(idx.into()).map(recap_pull))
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

    pub async fn query_replay(&self, encounter_idx: Option<u32>) -> Result<ReplayData, String> {
        // Guard dropped before the session lock below is taken
        let mut data = self.register_encounter(encounter_idx).await?.query().replay().await?;
        self.shared
            .read_session(|session| {
                if let Some(summary) = encounter_idx.and_then(|idx| session.finished_fight(idx.into())) {
                    apply_replay_icons(&mut data, summary);
                }
            })
            .await
            .ok_or("No active session")?;
        Ok(data)
    }
}

fn live_is_pvp(cache: &SessionCache) -> bool {
    cache
        .last_combat_encounter()
        .and_then(|e| e.ident.area_id)
        .is_some_and(is_pvp_area)
}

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

pub(super) fn recap_pull(summary: &EncounterSummary) -> RecapPull {
    RecapPull {
        end: Some(summary.duration_seconds as f32),
        raid_size: summary.raid_size,
        unexplained_deaths_are_stuck: summary.unexplained_deaths_are_stuck,
    }
}
