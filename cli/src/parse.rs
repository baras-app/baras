use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use baras_core::atomic_write::write_atomic;
use baras_core::output::{FightReport, LogReport, SCHEMA_VERSION, SignalMessage, log_started_at};
use clap::{Args, ValueEnum};

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::engine::{LogJob, ParsedLog, parse_log};
use crate::error::CliError;

#[derive(Args)]
pub struct ParseArgs {
    /// A combat log, or a folder of them
    path: PathBuf,
    /// Folder to write to. A folder of logs gets one subfolder per log
    #[arg(long, value_name = "FOLDER")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
    /// What to write
    #[arg(long, value_enum, value_delimiter = ',', default_values = ["events", "fights"])]
    with: Vec<Part>,
    /// Threads to parse with [default: one per core]
    #[arg(long)]
    threads: Option<NonZeroUsize>,
    /// Refuse logs larger than this
    #[arg(long)]
    max_bytes: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Part {
    /// One Parquet file per pull
    Events,
    /// summary.json
    Fights,
    /// signals.ndjson
    Signals,
    /// Not available yet
    Analysis,
}

pub fn run(args: &ParseArgs) -> Result<(), CliError> {
    if args.with.contains(&Part::Analysis) {
        return Err(CliError::NotAvailable("--with analysis"));
    }
    let is_folder = std::fs::metadata(&args.path)
        .map_err(CliError::read(&args.path))?
        .is_dir();
    if is_folder && args.log.date.is_some() {
        return Err(CliError::DateWithFolder);
    }
    if !is_folder {
        let definitions = Definitions::load(&args.log)?;
        return parse_one(args, &args.path, &args.out, &definitions);
    }

    let logs = logs_in(&args.path).map_err(CliError::read(&args.path))?;
    if logs.is_empty() {
        return Err(CliError::NoLogs(args.path.clone()));
    }
    let definitions = Definitions::load(&args.log)?;
    let mut failed = 0;
    for log in &logs {
        let out = args.out.join(log.file_stem().unwrap_or_default());
        if let Err(e) = parse_one(args, log, &out, &definitions) {
            eprintln!("skipped {}: {e}", log.display());
            failed += 1;
        }
    }
    match failed {
        0 => Ok(()),
        _ => Err(CliError::LogsFailed {
            failed,
            total: logs.len(),
        }),
    }
}

fn logs_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) && path.is_file() {
            logs.push(path);
        }
    }
    logs.sort();
    Ok(logs)
}

fn parse_one(args: &ParseArgs, path: &Path, out: &Path, definitions: &Definitions) -> Result<(), CliError> {
    let size = std::fs::metadata(path).map_err(CliError::read(path))?.len();
    if let Some(max) = args.max_bytes
        && size > max
    {
        return Err(CliError::TooLarge {
            path: path.to_path_buf(),
            size,
            max,
        });
    }
    let wants = |part| args.with.contains(&part);
    let started_at = log_started_at(path, args.log.date)?;
    std::fs::create_dir_all(out).map_err(CliError::write(out))?;
    let parsed = parse_log(&LogJob {
        path,
        started_at,
        definitions,
        events_to: wants(Part::Events).then_some(out),
        signals: wants(Part::Signals),
        names: args.log.hide_names(),
        threads: args.threads,
    })?;

    if wants(Part::Signals) {
        let file = out.join("signals.ndjson");
        ndjson(&parsed.signals)
            .and_then(|lines| write_atomic(&file, &lines))
            .map_err(CliError::write(&file))?;
    }
    if wants(Part::Fights) {
        let file = out.join("summary.json");
        serde_json::to_vec_pretty(&report(parsed, definitions))
            .map_err(io::Error::from)
            .and_then(|json| write_atomic(&file, &json))
            .map_err(CliError::write(&file))?;
    }
    Ok(())
}

fn report(parsed: ParsedLog, definitions: &Definitions) -> LogReport {
    LogReport {
        schema_version: SCHEMA_VERSION,
        engine_version: env!("CARGO_PKG_VERSION").to_string(),
        definitions_hash: definitions.hash.clone(),
        player: parsed.player,
        area: parsed.area,
        unparsed_lines: parsed.unparsed_lines,
        fights: parsed
            .pulls
            .into_iter()
            .map(|pull| FightReport::new(&pull.summary, pull.parquet_file))
            .collect(),
    }
}

fn ndjson(signals: &[SignalMessage]) -> io::Result<Vec<u8>> {
    let mut lines = Vec::new();
    for signal in signals {
        serde_json::to_writer(&mut lines, signal)?;
        lines.push(b'\n');
    }
    Ok(lines)
}
