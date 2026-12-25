//! The Replay tab's timers for every pull of a log, in an order that does not depend on the run.
//! The clock stands still, so only the log's own times count.

use clap::Args;
use serde::Serialize;
use std::path::{Path, PathBuf};

use baras_engine::fight::summary::FinishedFight;
use baras_engine::timer_replay::{ReplayLines, replay_timers};
use baras_engine::timers::TimerPreferences;
use baras_engine::{AreaLoader, GameTime};
use baras_types::{ReplayTimers, TimerDisplay};

use crate::isolated::{
    Error, Workspace, definition_loader, definitions_root, new_output_dir, run_worker, started_at, worker_binary,
};
use crate::sim_clock;

#[derive(Args, Debug)]
pub struct ReplayDumpArgs {
    /// Path to combat log file
    log: PathBuf,

    /// New folder for replay.json, one pull per line
    #[arg(long)]
    out: PathBuf,

    /// Defaults to baras-parse-worker beside this program
    #[arg(long)]
    worker: Option<PathBuf>,

    /// Folder holding `encounters/` (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,
}

#[derive(Serialize)]
struct Pull<'a> {
    fight_id: u64,
    name: &'a str,
    area_id: i64,
    start_time: String,
    lines: (Option<u64>, Option<u64>, Option<u64>),
    #[serde(skip_serializing_if = "Option::is_none")]
    not_replayed: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replay: Option<ReplayTimers>,
}

pub fn run(args: ReplayDumpArgs) -> Result<(), Error> {
    let work = Workspace::new("replay")?;
    new_output_dir(&args.out)?;
    let worker = worker_binary(args.worker)?;
    let definitions = definitions_root(args.definitions.as_deref());
    let session_date = started_at(&args.log)?;
    sim_clock::start(session_date)?;

    let parsed = run_worker(
        &worker,
        &args.log,
        &work.path().join("parsed"),
        &definitions,
        &["--summary-only"],
    )?;
    let loader = definition_loader(&definitions)?;
    let local_player_id = (!parsed.player.name.is_empty()).then_some(parsed.player.entity_id);

    let mut pulls = Vec::with_capacity(parsed.encounters.len());
    for summary in &parsed.encounters {
        let (not_replayed, replay) =
            match query_replay_timers(&args.log, session_date, summary, loader.as_ref(), local_player_id)? {
                Ok(replay) => (None, Some(replay)),
                Err(reason) => (Some(reason), None),
            };
        let pull = Pull {
            fight_id: summary.fight_id,
            name: &summary.name,
            area_id: summary.area_id,
            start_time: summary.started_at.iso(),
            lines: (
                summary.area_entered_line,
                summary.event_start_line,
                summary.event_end_line,
            ),
            not_replayed,
            replay,
        };
        pulls.push(serde_json::to_string(&pull)?);
    }
    let json = format!("[\n{}\n]\n", pulls.join(",\n"));
    std::fs::write(args.out.join("replay.json"), json)?;
    Ok(())
}

/// `query_replay_timers` of the app, with default preferences and every timer's sound on so its time is recorded.
/// The inner error says why a pull has no replay.
fn query_replay_timers(
    log: &Path,
    session_date: GameTime,
    summary: &FinishedFight,
    loader: &AreaLoader,
    local_player_id: Option<i64>,
) -> Result<Result<ReplayTimers, &'static str>, Error> {
    let (Some(_), Some(start), Some(end)) = (&summary.boss_name, summary.event_start_line, summary.event_end_line)
    else {
        return Ok(Err("no boss"));
    };
    let Some(mut definitions) = loader(summary.area_id) else {
        return Ok(Err("no definitions"));
    };
    for boss in &mut definitions.bosses {
        for timer in &mut boss.def.timers {
            timer.audio.enabled = true;
        }
    }
    let lines = ReplayLines {
        path: log,
        session_date,
        area_entered: summary.area_entered_line,
        start,
        end,
        fight_start: Some(summary.started_at.whole_second()),
        warm_from: None,
        hide_names: None,
    };
    let display = TimerDisplay {
        smooth_model_bars: true,
        ..TimerDisplay::default()
    };
    let replay = replay_timers(
        lines,
        definitions.bosses,
        TimerPreferences::default(),
        display,
        local_player_id,
    )?;
    let Some(mut replay) = replay else {
        return Ok(Err("starts elsewhere"));
    };
    put_in_order(&mut replay);
    Ok(Ok(replay))
}

/// Things of one moment come out of hash maps. Changes to one counter keep their order.
fn put_in_order(replay: &mut ReplayTimers) {
    replay.timers.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.stop.total_cmp(&b.stop))
            .then_with(|| a.end.total_cmp(&b.end))
    });
    replay.alerts.sort_by(|a, b| {
        a.t.total_cmp(&b.t)
            .then_with(|| (&a.id, &a.text).cmp(&(&b.id, &b.text)))
    });
    replay
        .cues
        .sort_by(|a, b| a.t.total_cmp(&b.t).then_with(|| a.id.cmp(&b.id)));
    replay.state.sort_by(|a, b| {
        a.t.total_cmp(&b.t)
            .then_with(|| (a.counter, &a.id).cmp(&(b.counter, &b.id)))
    });
}
