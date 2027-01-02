use baras_analysis::query::{LiveSnapshot, QueryContextGuard, QueryError, RecapFight};
use baras_analysis::storage::{FightRows, fight_filename};
use baras_engine::Engine;
use baras_engine::fight::FightKind;
use baras_engine::fight::metrics::COMPANION_ICON;
use baras_engine::fight::summary::FinishedFight;
use baras_types::{Discipline, PlayerDeath, RaidOverviewRow, ReplayData, ReplayEntityKind, TimeRange};
use std::path::PathBuf;
use std::sync::Arc;

use super::player_icons::{enrich_overview, icons_by_name, live_icons_by_name};
use super::{LiveSession, ServiceHandle};

enum Rows {
    Live(LiveSnapshot),
    /// Its file may be there already, but half written
    Unwritten(Arc<FightRows>),
    File(PathBuf),
}

impl Rows {
    fn of(session: &LiveSession, fight_id: Option<u32>) -> Self {
        let Some(idx) = fight_id else {
            return Self::Live(session.live_rows());
        };
        match session.unwritten_pull(idx) {
            Some(pull) => Self::Unwritten(pull),
            None => Self::File(session.encounters_dir().join(fight_filename(idx))),
        }
    }
}

/// Why a question about a fight is not answered
#[derive(Debug)]
pub enum NoAnswer {
    /// No log is open, or the pull going on has no line yet. The page gets null for it, as for a log without the data
    NothingYet,
    Failed(String),
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NothingYet => f.write_str("There is no fight to read yet"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

impl serde::Serialize for NoAnswer {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::NothingYet => serializer.serialize_unit(),
            Self::Failed(reason) => serializer.serialize_str(reason),
        }
    }
}

impl From<QueryError> for NoAnswer {
    fn from(error: QueryError) -> Self {
        match error {
            QueryError::Empty => Self::NothingYet,
            error => Self::Failed(error.to_string()),
        }
    }
}

impl From<NoAnswer> for String {
    fn from(answer: NoAnswer) -> Self {
        answer.to_string()
    }
}

impl ServiceHandle {
    /// The live buffer when `fight_id` is None; held for the query run on the guard.
    pub(crate) async fn register_encounter(&self, fight_id: Option<u32>) -> Result<QueryContextGuard<'_>, NoAnswer> {
        Ok(self.register_encounter_with(fight_id, |_| ()).await?.0)
    }

    /// `live`: what a query needs to know of a pull still going. A finished one has its fight in the guard
    async fn register_encounter_with<T>(
        &self,
        fight_id: Option<u32>,
        live: impl FnOnce(&LiveSession) -> T,
    ) -> Result<(QueryContextGuard<'_>, Option<T>), NoAnswer> {
        // The session is free again before the wait for another query: the log loop needs it every round
        let (live, rows) = self
            .shared
            .read_session(|session| {
                let live = fight_id.is_none().then(|| live(session));
                (live, Rows::of(session, fight_id))
            })
            .await
            .ok_or(NoAnswer::NothingYet)?;
        let context = &self.shared.query_context;
        let ctx = match rows {
            Rows::Live(rows) => context.register_live_rows(rows).await?,
            Rows::Unwritten(pull) => context.register_fight(&pull).await?,
            Rows::File(path) => context.register_parquet(&path).await?,
        };
        Ok((ctx, live))
    }

    /// Each player's discipline at the time (finished pull) or now (live)
    pub async fn query_raid_overview(
        &self,
        fight_id: Option<u32>,
        time_range: Option<TimeRange>,
        duration_secs: Option<f32>,
    ) -> Result<Vec<RaidOverviewRow>, NoAnswer> {
        let (ctx, live) = self
            .register_encounter_with(fight_id, |session| (live_is_pvp(session), live_icons_by_name(session)))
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

    pub async fn query_player_deaths(&self, fight_id: Option<u32>) -> Result<Vec<PlayerDeath>, NoAnswer> {
        // Finished pulls only: a live one never reads a death as a /stuck
        let (ctx, live) = self
            .register_encounter_with(fight_id, |session| live_is_pvp(session))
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
        fight_id: Option<u32>,
        player_name: String,
        death_time_secs: f32,
    ) -> Result<baras_types::DeathRecap, NoAnswer> {
        let ctx = self.register_encounter(fight_id).await?;
        let pull = ctx.fight().map(recap_pull).unwrap_or_default();
        ctx.query()
            .query_death_recap(&player_name, death_time_secs, pull)
            .await
            .map_err(Into::into)
    }

    pub async fn query_replay(&self, fight_id: Option<u32>) -> Result<ReplayData, NoAnswer> {
        let ctx = self.register_encounter(fight_id).await?;
        let mut data = ctx.query().replay().await?;
        if let Some(fight) = ctx.fight() {
            apply_replay_icons(&mut data, fight);
        }
        Ok(data)
    }
}

fn is_pvp(fight: &FinishedFight) -> bool {
    fight.kind == FightKind::Pvp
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
        } else if entity.kind == ReplayEntityKind::Companion {
            entity.class_icon = Some(COMPANION_ICON.to_string());
        }
    }
}

pub(super) fn recap_pull(summary: &FinishedFight) -> RecapFight {
    RecapFight {
        end: Some(summary.duration_seconds as f32),
        raid_size: summary.raid_size,
        unexplained_deaths_are_stuck: summary.unexplained_deaths_are_stuck,
    }
}
