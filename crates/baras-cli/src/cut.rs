use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::output::{FightLines, cut_fight, log_file_name};
use baras_engine::log::{HiddenNames, log_started_at};
use baras_engine::{Engine, Log, TimerScope};
use clap::Args;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;

#[derive(Args)]
pub struct CutArgs {
    /// The combat log to cut from
    path: PathBuf,
    /// The fight's fight_id in summary.json
    #[arg(long)]
    fight: u64,
    /// File to write, or an existing folder to write a log named by the game's own rule into
    #[arg(long, value_name = "PATH")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
}

pub fn run(args: &CutArgs) -> Result<(), CliError> {
    let log = std::fs::read(&args.path).map_err(CliError::read(&args.path))?;
    // A log without a date is refused before it is read
    log_started_at(&args.path, args.log.date)?;
    let definitions = Definitions::load(&args.log)?;
    let mut source = Log::open(&args.path)?;
    if let Some(date) = args.log.date {
        source = source.on_date(date);
    }
    let mut engine = Engine::new().with_encounters(definitions.encounters()?.scope(TimerScope::ForPhases));
    engine.run(source.events()?, |_, _| {})?;

    let found = engine
        .fights()
        .iter()
        .find(|fight| fight.fight_id == args.fight)
        .and_then(|fight| Some((fight, FightLines::of(fight)?)));
    let Some((fight, lines)) = found else {
        let known: Vec<_> = engine.fights().iter().map(|fight| fight.fight_id.to_string()).collect();
        return Err(CliError::NoFight {
            path: args.path.clone(),
            fight: args.fight,
            known: known.join(", "),
        });
    };

    let mut cut = cut_fight(&log, &lines).concat();
    if let Some(hide) = args.log.hide_names() {
        // Numbered over the whole log, so a player has the same number here as in `parse`
        cut = HiddenNames::scan(&log, hide).rewrite(&cut);
    }
    let out = match args.out.is_dir() {
        true => args.out.join(log_file_name(fight.started_at.whole_second().naive())),
        false => args.out.clone(),
    };
    write_new(&out, &cut).map_err(CliError::write(&out))
}

/// Never over an existing file: the folder can be the one the game logs to
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    File::create_new(path)?.write_all(bytes)
}
