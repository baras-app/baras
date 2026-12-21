//! One run's summary line: clock, kills, clear and timed-run result.

use baras_types::history::{PullRow, RunSummary, RunTimer, TimerStart, difficulty_parts};

use super::end_ms;
use crate::history::catalog::AreaCatalog;
use crate::history::time::{iso_of, start_ms_of};

pub(super) fn summarize(
    g: &[&PullRow],
    window: Option<(i64, i64)>,
    prev_end: Option<i64>,
    timer_starts: &[TimerStart],
    path: Option<&str>,
    catalog: &AreaCatalog,
) -> RunSummary {
    let first = g[0];
    let (tier, size) = difficulty_parts(&first.difficulty);
    let tier_key = tier.to_lowercase();
    let def = catalog.area(first.area_id);
    let final_kill = g.iter().find(|r| r.success && def.is_some_and(|a| a.is_final(&r.boss)));
    let last_end = g.iter().map(|r| end_ms(r)).max().unwrap_or(first.start_ms);
    // The in-game timed run needs every required boss down, not just the last one
    let full_clear = def.is_some_and(|a| {
        a.bosses_at(&tier_key, size)
            .all(|b| g.iter().any(|r| r.success && r.boss == b.name))
    });

    // Every run gets a clock: from the timer start line (else the first pull)
    // to the final kill, or to the last pull's end when the run was not cleared
    let start = timer_starts
        .iter()
        .filter(|t| t.area_id == first.area_id)
        .filter_map(|t| start_ms_of(&t.time))
        .filter(|&ms| ms <= first.start_ms && prev_end.is_none_or(|p| ms > p))
        .max();
    let started = start.unwrap_or(first.start_ms);
    let elapsed_secs = (final_kill.map_or(last_end, |k| end_ms(k)) - started) / 1000;
    let limit_secs = def.and_then(|a| a.timer_at(&tier_key, size)).and_then(|r| r.limit_secs);
    let timer = RunTimer {
        started: iso_of(started),
        from_first_pull: start.is_none(),
        elapsed_secs,
        limit_secs,
        achieved: limit_secs.map(|l| full_clear && elapsed_secs <= i64::from(l)),
    };

    let played = g.iter().find(|r| r.discipline.is_some()).unwrap_or(&first);
    RunSummary {
        filename: first.filename.clone(),
        path: path.map(str::to_string),
        archived: false,
        start_ms: first.start_ms,
        character: first.character.clone(),
        discipline: played.discipline.clone(),
        discipline_icon: played.discipline_icon.clone(),
        role: played.role.clone(),
        role_icon: played.role_icon.clone(),
        server: first.server.clone(),
        game_version: first.game_version.clone(),
        operation: def.map_or_else(|| first.operation.clone(), |a| a.name.clone()),
        area_id: first.area_id,
        is_flashpoint: first.is_flashpoint,
        is_uprising: def.is_some_and(|a| a.area_type == crate::dsl::AreaType::Uprising),
        difficulty: first.difficulty.clone(),
        tier: tier.to_string(),
        group_size: size,
        started: first.timestamp.clone(),
        ended: iso_of(last_end),
        pulls: g.len() as u32,
        // Matches `bosses_total`: optional encounters never count as a boss kill
        kills: g
            .iter()
            .filter(|r| r.success && !def.is_some_and(|a| a.is_optional(&r.boss)))
            .count() as u32,
        bosses_total: def.map_or(0, |a| a.bosses_at(&tier_key, size).count() as u32),
        // A last-boss lockout ends an operation without clearing it. Flashpoint
        // definitions list bonus bosses, so there the final kill still decides.
        cleared: final_kill.is_some() && (first.is_flashpoint || full_clear),
        deaths: g.iter().map(|r| u32::from(r.deaths)).sum(),
        my_deaths: g.iter().map(|r| u32::from(r.my_deaths)).sum(),
        pull_secs: g.iter().map(|r| r.duration_seconds).sum(),
        span_secs: (last_end - first.start_ms) / 1000,
        instance_secs: window.map(|(a, b)| (b - a) / 1000),
        timer,
        tags: Vec::new(),
        note: String::new(),
        hidden: false,
    }
}
