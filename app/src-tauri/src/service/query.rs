use baras_analysis::query::{LiveSnapshot, QueryContextGuard, RecapPull};
use baras_analysis::storage::{FinishedPull, encounter_filename};
use baras_engine::Engine;
use baras_engine::encounter::PhaseType;
use baras_engine::encounter::summary::FinishedFight;
use baras_types::{Discipline, PlayerDeath, RaidOverviewRow, ReplayData, TimeRange};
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

    /// `live`: what a query needs to know of a pull still going. A finished one has its fight in the guard
    async fn register_encounter_with<T>(
        &self,
        encounter_idx: Option<u32>,
        live: impl FnOnce(&LiveSession) -> T,
    ) -> Result<(QueryContextGuard<'_>, Option<T>), String> {
        // The session is free again before the wait for another query: the log loop needs it every round
        let (live, rows) = self
            .shared
            .read_session(|session| {
                let live = encounter_idx.is_none().then(|| live(session));
                (live, Rows::of(session, encounter_idx))
            })
            .await
            .ok_or("No active session")?;
        let context = &self.shared.query_context;
        let ctx = match rows {
            Rows::Live(rows) => context.register_live_rows(rows).await?,
            Rows::Unwritten(pull) => context.register_pull(&pull).await?,
            Rows::File(path) => context.register_parquet(&path).await?,
        };
        Ok((ctx, live))
    }

    /// Each player's discipline at the time (finished pull) or now (live)
    pub async fn query_raid_overview(
        &self,
        encounter_idx: Option<u32>,
        time_range: Option<TimeRange>,
        duration_secs: Option<f32>,
    ) -> Result<Vec<RaidOverviewRow>, String> {
        let (ctx, live) = self
            .register_encounter_with(encounter_idx, |session| {
                (live_is_pvp(session), live_icons_by_name(session))
            })
            .await?;
        let finished = || ctx.fight().map(|fight| (is_pvp(fight), icons_by_name(fight)));
        let (is_pvp, icons) = live.or_else(finished).unwrap_or_default();

        let mut results = ctx
            .query()
            .query_raid_overview(time_range.as_ref(), duration_secs, is_pvp)
            .await?;
        enrich_overview(&mut results, &icons);
        Ok(results)
    }

    pub async fn query_player_deaths(&self, encounter_idx: Option<u32>) -> Result<Vec<PlayerDeath>, String> {
        // Finished pulls only: a live one never reads a death as a /stuck
        let (ctx, live) = self
            .register_encounter_with(encounter_idx, |session| live_is_pvp(session))
            .await?;
        let is_pvp = live.unwrap_or_else(|| ctx.fight().is_some_and(is_pvp));
        let pull = ctx.fight().map(recap_pull);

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
        let ctx = self.register_encounter(encounter_idx).await?;
        let pull = ctx.fight().map(recap_pull).unwrap_or_default();
        ctx.query().query_death_recap(&player_name, death_time_secs, pull).await
    }

    pub async fn query_replay(&self, encounter_idx: Option<u32>) -> Result<ReplayData, String> {
        let ctx = self.register_encounter(encounter_idx).await?;
        let mut data = ctx.query().replay().await?;
        if let Some(fight) = ctx.fight() {
            apply_replay_icons(&mut data, fight);
        }
        Ok(data)
    }
}

fn is_pvp(fight: &FinishedFight) -> bool {
    fight.kind == PhaseType::PvP
}

fn live_is_pvp(engine: &Engine) -> bool {
    engine.latest_fight().is_some_and(|fight| fight.pvp().is_some())
}

pub(super) fn apply_replay_icons(data: &mut ReplayData, summary: &FinishedFight) {
    for entity in &mut data.entities {
        if let Some(pm) = summary.players.iter().find(|pm| pm.name == entity.name) {
            entity.discipline_id = pm.discipline.map(Discipline::guid);
            entity.class_icon = pm.class_icon.clone();
            entity.role_icon = pm.role_icon.clone();
            entity.faction = pm.pvp_faction;
        }
    }
}

pub(super) fn recap_pull(summary: &FinishedFight) -> RecapPull {
    RecapPull {
        end: Some(summary.duration_seconds as f32),
        raid_size: summary.raid_size,
        unexplained_deaths_are_stuck: summary.unexplained_deaths_are_stuck,
    }
}
