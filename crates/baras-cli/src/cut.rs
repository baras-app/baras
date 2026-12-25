use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::output::{PullLines, cut_pull, log_file_name};
use baras_engine::log::HiddenNames;
use clap::Args;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;
use crate::pulls;

#[derive(Args)]
pub struct CutArgs {
    /// The combat log to cut from
    path: PathBuf,
    /// The pull's number, as `pulls` lists it (encounter_id in summary.json)
    #[arg(long)]
    pull: u64,
    /// File to write, or an existing folder to write a log named by the game's own rule into
    #[arg(long, value_name = "PATH")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
}

pub fn run(args: &CutArgs) -> Result<(), CliError> {
    let log = std::fs::read(&args.path).map_err(CliError::read(&args.path))?;
    // Names are hidden in the cut lines, not in what finds the pull
    let unhidden = LogArgs {
        names: None,
        ..args.log.clone()
    };
    let engine = pulls::read(&args.path, &unhidden, &Definitions::load(&args.log)?)?;
    let fight = pulls::find(&engine, &args.path, args.pull)?;
    let lines = PullLines::of(fight).ok_or_else(|| pulls::no_pull(&engine, &args.path, args.pull))?;

    let mut cut = cut_pull(&log, &lines).concat();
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
