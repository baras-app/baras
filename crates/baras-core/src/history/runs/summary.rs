use baras_engine::facts::{AreaCatalog, Run};
use baras_types::history::{PullRow, RunSummary, RunTimer};
use baras_types::{AreaType, Tier};

use super::RunSource;
use crate::history::time::ms_of;

pub(super) fn summarize(run: &Run, g: &[&PullRow], source: &RunSource, catalog: &AreaCatalog) -> RunSummary {
    let first = g[0];
    let def = catalog.area(run.area_id);
    let played = g.iter().find(|r| r.discipline.is_some()).unwrap_or(&first);
    RunSummary {
        filename: first.filename.clone(),
        path: source.path.clone(),
        archived: source.archived,
        start_ms: first.start_ms,
        character: first.character.clone(),
        discipline: played.discipline.clone(),
        discipline_icon: played.discipline_icon.clone(),
        role: played.role.clone(),
        role_icon: played.role_icon.clone(),
        server: first.server.clone(),
        game_version: first.game_version.clone(),
        operation: def.map_or_else(|| first.operation.clone(), |a| a.name.clone()),
        area_id: run.area_id,
        is_flashpoint: first.is_flashpoint,
        is_uprising: def.is_some_and(|a| a.area_type == AreaType::Uprising),
        difficulty: run.difficulty.clone(),
        tier: run.tier.map_or("", Tier::name).to_string(),
        group_size: run.group_size,
        started: first.timestamp.clone(),
        ended: run.ended.iso(),
        pulls: g.len() as u32,
        kills: run.kills,
        bosses_total: run.bosses_total,
        cleared: run.cleared,
        deaths: g.iter().map(|r| u32::from(r.deaths)).sum(),
        my_deaths: g.iter().map(|r| u32::from(r.my_deaths)).sum(),
        pull_secs: g.iter().map(|r| r.duration_seconds).sum(),
        span_secs: (ms_of(run.ended) - first.start_ms) / 1000,
        instance_secs: run
            .in_instance
            .map(|(entered, left)| (ms_of(left) - ms_of(entered)) / 1000),
        timer: RunTimer {
            started: run.clock.started.iso(),
            from_first_pull: run.clock.from_first_fight,
            elapsed_secs: run.clock.elapsed_secs,
            limit_secs: run.clock.limit_secs,
            achieved: run.clock.achieved,
        },
        tags: Vec::new(),
        note: String::new(),
        hidden: false,
    }
}
