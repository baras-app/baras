use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::output::{FightLines, cut_fight, log_file_name};
use baras_engine::log::HiddenNames;
use baras_engine::shown;
use clap::Args;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;
use crate::{fights, stderr};

#[derive(Args)]
pub struct CutArgs {
    /// The combat log to cut from
    path: PathBuf,
    /// The fight's number, as `fights` lists it (fight_id in summary.json)
    #[arg(long, allow_negative_numbers = true, value_parser = fights::fight_number)]
    fight: u64,
    /// File to write, or an existing folder to write a log named by the game's own rule into
    #[arg(long, value_name = "PATH")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
}

pub fn run(args: &CutArgs) -> Result<(), CliError> {
    let log = std::fs::read(&args.path).map_err(CliError::read(&args.path))?;
    // Names are hidden in the cut lines, not in what finds the fight
    let unhidden = LogArgs {
        names: None,
        ..args.log.clone()
    };
    let engine = fights::read(&args.path, &unhidden, &Definitions::load(&args.log)?)?;
    let fight = fights::find(&engine, &args.path, args.fight)?;
    let lines = FightLines::of(fight).ok_or_else(|| fights::no_fight(&engine, &args.path, args.fight))?;

    let mut cut = cut_fight(&log, &lines).concat();
    if let Some(hide) = args.log.hide_names() {
        // Numbered over the whole log, so a player has the same number here as in `parse`
        cut = HiddenNames::scan(&log, hide).rewrite(&cut);
    }
    let out = match args.out.is_dir() {
        true => args.out.join(log_file_name(fight.started_at.whole_second())),
        false => args.out.clone(),
    };
    write_new(&out, &cut).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => CliError::AlreadyThere(out.clone()),
        _ => CliError::write(&out)(e),
    })?;
    stderr::note(format_args!("wrote {}", shown(&out)));
    Ok(())
}

/// Never over an existing file: the folder can be the one the game logs to
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    File::create_new(path)?.write_all(bytes)
}
