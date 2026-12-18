//! Dev CLI over combat logs: effect-tracker timelines (`--effects-timeline`)
//! and boss map pages (`--map-pages`). Timers are checked in the app's Replay
//! tab, which runs the real pipeline (`baras_core::timers::replay_timers`).

mod effects_timeline;
mod map_pages;
mod page_alpha;

use std::path::PathBuf;

use clap::{ArgGroup, Parser};

#[derive(Parser, Debug)]
#[command(name = "baras-validate")]
#[command(about = "Replay combat logs for effect timelines and boss map pages")]
#[command(version)]
#[command(group(ArgGroup::new("mode").required(true).args(["map_pages", "effects_timeline"])))]
struct Args {
    /// Path to combat log file
    #[arg(short, long)]
    log: PathBuf,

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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if let Some(out) = &args.effects_timeline {
        return effects_timeline::run(&args.log, args.definitions.as_deref(), out);
    }
    if let Some(index) = &args.map_pages {
        return map_pages::run(&args.log, args.definitions.as_deref(), index);
    }
    Ok(())
}
