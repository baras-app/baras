//! Timers are checked in the app's Replay tab (`baras_core::timers::replay_timers`), not here.

mod cue_log;
mod effects_timeline;
mod game_path;
mod isolated;
mod live_path;
mod map_pages;
mod page_alpha;
mod replay_dump;
mod row_diff;
mod session_path;
mod sim_clock;

use std::path::PathBuf;

use clap::{ArgGroup, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "baras-validate")]
#[command(about = "Replay combat logs for effect timelines and boss map pages")]
#[command(version)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
#[command(group(ArgGroup::new("mode").required(true).args(["map_pages", "effects_timeline"])))]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,

    /// Path to combat log file
    #[arg(short, long, required = true)]
    log: Option<PathBuf>,

    /// Print the map pages each boss fight in the log used, as `boss id<TAB>image`
    /// lines. Takes the maps repository's `pages.v2.toml`.
    #[arg(long)]
    map_pages: Option<PathBuf>,

    /// Replay the whole log through the effect tracker and write its timeline
    /// here. `--definitions` then points at the definitions root holding
    /// `effects/` and `encounters/`.
    #[arg(long)]
    effects_timeline: Option<PathBuf>,

    /// Path to definitions directory (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Play a log back as if the game were writing it now, or compare two such runs
    Live(live_path::LiveArgs),
    /// Write the Replay tab's timers of every pull in a log
    Replay(replay_dump::ReplayArgs),
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    match args.command {
        Some(Command::Live(live)) => return live_path::run(live),
        Some(Command::Replay(replay)) => return replay_dump::run(replay),
        None => {}
    }
    let log = args.log.ok_or("--log is required")?;
    if let Some(out) = &args.effects_timeline {
        return effects_timeline::run(&log, args.definitions.as_deref(), out);
    }
    if let Some(index) = &args.map_pages {
        return map_pages::run(&log, args.definitions.as_deref(), index);
    }
    Ok(())
}
