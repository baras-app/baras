mod cue_log;
mod effects_timeline;
mod game_path;
mod isolated;
mod live_path;
mod map_pages;
mod page_alpha;
mod replay_check;
mod replay_dump;
mod row_diff;
mod sim_clock;
mod timer_history;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Checks and generators for working on BARAS itself
#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Rebuild timer_history.json: every version of each boss timer in all releases and the working tree
    TimerHistory,
    /// Print the map pages each boss fight of a log used, as `boss id<TAB>image` lines
    MapPages(map_pages::MapPagesArgs),
    /// Play a log back as if the game were writing it now
    Live(live_path::LiveArgs),
    /// Compare the Parquet rows of two output folders; exit code 1 when they differ
    LiveDiff { a: PathBuf, b: PathBuf },
    /// Write the Replay tab's timers of every pull in a log
    ReplayDump(replay_dump::ReplayDumpArgs),
    /// Print the timers, phases, counters, cues and alerts of one pull, for the scoring scripts
    ReplayCheck(replay_check::ReplayCheckArgs),
    /// Write every change the effect tracker makes over a log, and which effect rules the log covers
    EffectsTimeline(effects_timeline::EffectsTimelineArgs),
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::TimerHistory => timer_history::run(),
        Command::MapPages(args) => map_pages::run(args),
        Command::Live(args) => live_path::run(args),
        Command::LiveDiff { a, b } => match row_diff::run(&a, &b) {
            Ok(true) => return ExitCode::FAILURE,
            result => result.map(|_| ()),
        },
        Command::ReplayDump(args) => replay_dump::run(args),
        Command::ReplayCheck(args) => replay_check::run(args),
        Command::EffectsTimeline(args) => effects_timeline::run(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
