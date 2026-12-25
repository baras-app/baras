//! One pull of a log through the Replay tab's timers, every run printed as a tab-separated row.
//! The timer scoring scripts read these rows: keep their columns.

use baras_engine::GameTime;
use std::path::PathBuf;

use chrono::{NaiveDate, NaiveTime};
use clap::Args;

use baras_engine::dsl::{LoadedBoss, load_bosses_from_file};
use baras_engine::timer_replay::{ReplayLines, replay_timers};
use baras_engine::timers::TimerPreferences;
use baras_types::TimerDisplay;

use crate::isolated::Error;

#[derive(Args)]
pub struct ReplayCheckArgs {
    /// Path to combat log file
    log: PathBuf,

    /// The boss's definition file
    definition: PathBuf,

    /// Line the area was entered on. Lines count from 1, empty ones do not
    area_entered_line: u64,

    start_line: u64,

    end_line: u64,

    /// Day the log was started, as YYYY-MM-DD
    date: NaiveDate,

    /// Do not smooth the bars a boss model drives
    #[arg(long)]
    raw: bool,

    /// Turn every timer's sound on, to check it plays when the bar reaches zero
    #[arg(long)]
    audio: bool,

    /// Run the log from this line up to the pull first, unrecorded: what a live session carries in
    #[arg(long, value_name = "LINE")]
    warm: Option<u64>,
}

pub fn run(args: ReplayCheckArgs) -> Result<(), Error> {
    let mut bosses = load_bosses_from_file(&args.definition)?;
    if args.audio {
        for timer in bosses.iter_mut().flat_map(|b| &mut b.timers) {
            timer.audio.enabled = true;
        }
    }
    let lines = ReplayLines {
        path: &args.log,
        session_date: GameTime::from_log(args.date.and_time(NaiveTime::MIN)),
        area_entered: Some(args.area_entered_line),
        start: args.start_line,
        end: args.end_line,
        fight_start: None,
        warm_from: args.warm,
        hide_names: None,
    };
    let display = TimerDisplay {
        smooth_model_bars: !args.raw,
        ..TimerDisplay::default()
    };
    let bosses = LoadedBoss::for_file(bosses, &args.definition);
    let out = replay_timers(lines, bosses, TimerPreferences::default(), display, None)?.unwrap_or_default();
    for t in &out.timers {
        let moves: Vec<String> = t.moves.iter().map(|(at, end)| format!("{at:.2}:{end:.2}")).collect();
        let shared: Vec<String> = t.ties.iter().map(|(at, n)| format!("{at:.2}:{n}")).collect();
        println!(
            "TIMER\t{}\t{:.2}\t{:.2}\t{:.2}\t{:?}\t{}\t{}\t{}\t{}",
            t.id,
            t.start,
            t.end,
            t.stop,
            t.ended,
            t.show_at_secs,
            moves.join(";"),
            t.window_secs,
            shared.join(";")
        );
    }
    for c in &out.state {
        println!(
            "STATE\t{:.1}\t{}\t{}\t{}",
            c.t,
            if c.counter { "counter" } else { "phase" },
            c.id,
            c.value
        );
    }
    for c in &out.cues {
        println!("CUE\t{:.2}\t{}", c.t, c.id);
    }
    for al in &out.alerts {
        println!("ALERT\t{:.1}\t{}\t{}", al.t, al.text, al.id);
    }
    Ok(())
}
