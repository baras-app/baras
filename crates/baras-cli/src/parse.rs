mod csv;
mod folder;

use baras_engine::shown;
use std::collections::HashMap;
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::output::{FightAttribution, FightReport, LogArea, LogPlayer, LogReport, RunReport, SignalMessage};
use baras_analysis::storage::{FightRecorder, FightRows, StorageError, fight_filename};
use baras_engine::atomic_write::write_atomic;
use baras_engine::game_data::effect_id;
use baras_engine::log::{Events, LogError};
use baras_engine::{Encounters, Engine, Log, RULES_VERSION, SCHEMA_VERSION, TimerScope, VERSION};
use clap::{Args, ValueEnum};
use rayon::prelude::*;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;
use crate::stderr;

const STANDARD_INPUT: &str = "-";

#[derive(Args)]
pub struct ParseArgs {
    /// A combat log, a folder of them, or - to read one from standard input (with --date)
    path: PathBuf,
    /// Folder to write to. A folder of logs gets one subfolder per log
    #[arg(long, value_name = "FOLDER")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
    /// What to write
    #[arg(long, value_enum, value_delimiter = ',', default_values = ["events", "fights"])]
    with: Vec<Part>,
    /// How to write events and fights. summary.json comes with both
    #[arg(long, value_enum, default_value = "parquet")]
    format: Format,
    /// Threads to parse with, at most one per core [default: one per core]
    #[arg(long)]
    threads: Option<NonZeroUsize>,
    /// Refuse logs larger than this
    #[arg(long)]
    max_bytes: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Part {
    /// One file per fight
    Events,
    /// summary.json
    Fights,
    /// signals.ndjson
    Signals,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Parquet,
    /// For spreadsheets. Fights also become fights.csv and players.csv
    Csv,
}

struct Job<'a> {
    args: &'a ParseArgs,
    encounters: Encounters,
    definitions_hash: String,
    /// Write each fight on another thread while the engine goes on. A folder has its threads busy with other logs
    spread: bool,
}

pub fn run(args: &ParseArgs) -> Result<(), CliError> {
    let is_folder = args.path != Path::new(STANDARD_INPUT)
        && std::fs::metadata(&args.path)
            .map_err(CliError::read(&args.path))?
            .is_dir();
    if is_folder && args.log.date.is_some() {
        return Err(CliError::DateWithFolder);
    }
    let logs = match is_folder {
        true => logs_in(&args.path).map_err(CliError::read(&args.path))?,
        false => vec![args.path.clone()],
    };
    if logs.is_empty() {
        return Err(CliError::NoLogs(args.path.clone()));
    }

    let encounters = Definitions::load(&args.log)?.encounters()?;
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let threads = args.threads.map_or(cores, |threads| threads.get().min(cores));
    let job = Job {
        args,
        definitions_hash: encounters.hash().unwrap_or_default(),
        encounters: encounters.with_scope(TimerScope::ForPhases),
        spread: !is_folder && threads > 1,
    };
    // A single log has the engine on this thread
    let helpers = if is_folder { threads } else { threads.max(2) - 1 };
    if let Err(e) = rayon::ThreadPoolBuilder::new().num_threads(helpers).build_global() {
        stderr::warning(format_args!("--threads not used: {e}"));
    }
    if !is_folder {
        job.parse(&args.path, &args.out)?;
        stderr::note(format_args!("wrote {}", shown(&args.out)));
        return Ok(());
    }

    let failed = logs
        .par_iter()
        .filter(|log| {
            let out = args.out.join(log.file_stem().unwrap_or_default());
            job.parse(log, &out)
                .inspect_err(|e| stderr::warning(format_args!("skipped {}: {e}", shown(log))))
                .is_err()
        })
        .count();
    if failed < logs.len() {
        let done = logs.len() - failed;
        stderr::note(format_args!(
            "wrote {done} of {} logs to {}",
            logs.len(),
            shown(&args.out)
        ));
    }
    match failed {
        0 => Ok(()),
        _ => Err(CliError::LogsFailed {
            failed,
            total: logs.len(),
        }),
    }
}

/// Without the empty ones the game leaves behind, and without links: an unpacked upload could point anywhere
fn logs_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
            && std::fs::metadata(&path).is_ok_and(|file| file.is_file() && file.len() > 0)
        {
            if entry.file_type()?.is_symlink() {
                stderr::warning(format_args!(
                    "skipped {}: it is a link. Pass it alone to read it",
                    shown(&path)
                ));
                continue;
            }
            logs.push(path);
        }
    }
    logs.sort();
    Ok(logs)
}

impl Job<'_> {
    fn wants(&self, part: Part) -> bool {
        self.args.with.contains(&part)
    }

    fn open(&self, path: &Path) -> Result<Log, CliError> {
        let mut log = if path == Path::new(STANDARD_INPUT) {
            standard_input(self.args.max_bytes)?
        } else {
            let size = std::fs::metadata(path).map_err(CliError::read(path))?.len();
            if let Some(max) = self.args.max_bytes
                && size > max
            {
                return Err(CliError::TooLarge {
                    path: path.to_path_buf(),
                    size,
                    max,
                });
            }
            Log::open(path)?
        };
        if let Some(date) = self.args.log.date {
            log = log.on_date(date);
        }
        if let Some(hide) = self.args.log.hide_names() {
            log = log.hide_names(hide);
        }
        Ok(log)
    }

    fn parse(&self, path: &Path, out: &Path) -> Result<(), CliError> {
        let events = self.open(path)?.events()?;
        let is_new = !out.exists();
        folder::prepare(out)?;
        self.write(path, events, out).inspect_err(|_| {
            if is_new {
                folder::leave(out);
            }
        })
    }

    fn write(&self, path: &Path, mut events: Events, out: &Path) -> Result<(), CliError> {
        let format = self.args.format;
        let failed: Mutex<Option<CliError>> = Mutex::new(None);
        let save = &|rows: FightRows| {
            if let Err(e) = format.write_events(&rows, out) {
                failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(e);
            }
        };

        let mut engine = Engine::new().with_encounters(self.encounters.clone());
        let mut recorder = self.wants(Part::Events).then(|| FightRecorder::new(0, None));
        let mut events_files = HashMap::new();
        let mut signals = self.wants(Part::Signals).then(FightAttribution::default);
        let mut messages = Vec::new();
        let mut is_log = false;
        rayon::in_place_scope(|scope| {
            engine.run(&mut events, |engine, step| {
                is_log |= step.event.is_some();
                if let Some(signals) = &mut signals {
                    let is_boss_fight = |id| engine.finished_fight(id).is_some_and(|fight| fight.boss_id.is_some());
                    messages.extend(signals.push(&step.signals, is_boss_fight));
                    if let Some(line) = step.event.as_ref().filter(|line| line.effect.id == effect_id::DEATH) {
                        signals.death_line(line);
                    }
                }
                if let Some(recorder) = &mut recorder
                    && let Some(rows) = recorder.record(engine, step)
                    && let Some(fight) = &rows.fight
                {
                    events_files.insert(fight.fight_id, format.events_file(rows.file));
                    match self.spread {
                        true => scope.spawn(move |_| save(rows)),
                        false => save(rows),
                    }
                }
            })
        })?;
        if let Some(e) = failed.into_inner().unwrap_or_else(|p| p.into_inner()) {
            return Err(e);
        }
        if !is_log {
            return Err(LogError::NotALog(path.to_path_buf()).into());
        }

        if let Some(mut signals) = signals {
            messages.extend(signals.finish());
            write_file(&out.join("signals.ndjson"), ndjson(&messages))?;
        }
        if self.wants(Part::Fights) {
            let report = self.report(&engine, events.unread_lines(), &events_files);
            if format == Format::Csv {
                write_file(&out.join("fights.csv"), csv::fights(&report.fights, &events_files))?;
                write_file(&out.join("players.csv"), csv::players(&report.fights))?;
            }
            let json = serde_json::to_vec_pretty(&report).map_err(io::Error::from);
            write_file(&out.join("summary.json"), json)?;
        }
        Ok(())
    }

    fn report(&self, engine: &Engine, unparsed_lines: u64, events_files: &HashMap<u64, String>) -> LogReport {
        let parquet_file = |id| match self.args.format {
            Format::Parquet => events_files.get(&id).cloned(),
            Format::Csv => None,
        };
        LogReport {
            schema_version: SCHEMA_VERSION,
            engine_version: VERSION.to_string(),
            rules_version: RULES_VERSION,
            definitions_hash: self.definitions_hash.clone(),
            player: engine.player().as_ref().map(LogPlayer::from),
            area: engine.area().as_ref().map(LogArea::from),
            unparsed_lines,
            fights: engine
                .fights()
                .iter()
                .map(|fight| FightReport::new(fight, parquet_file(fight.fight_id)))
                .collect(),
            runs: engine
                .now()
                .into_iter()
                .flat_map(|now| engine.run_timer().runs(now))
                .map(|run| RunReport::new(&run, engine))
                .collect(),
        }
    }
}

impl Format {
    fn events_file(self, number: u32) -> String {
        match self {
            Self::Parquet => fight_filename(number),
            Self::Csv => format!("{number:04}.csv"),
        }
    }

    fn write_events(self, rows: &FightRows, out: &Path) -> Result<(), CliError> {
        if self == Self::Csv {
            let path = out.join(self.events_file(rows.file));
            return csv::write_events(rows, &path).map_err(CliError::write(&path));
        }
        rows.write(out)
            .map_err(|StorageError::Write { path, source }| CliError::Write {
                path,
                source: io::Error::other(source),
            })
    }
}

/// Held whole only when its size has to be known first
fn standard_input(max_bytes: Option<u64>) -> Result<Log, CliError> {
    let Some(max) = max_bytes else {
        return Ok(Log::from_reader(io::stdin()));
    };
    let mut bytes = Vec::new();
    io::stdin()
        .take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .and_then(|size| match size as u64 > max {
            true => Err(io::Error::other(format!("more than the --max-bytes of {max}"))),
            false => Ok(()),
        })
        .map_err(CliError::read(Path::new("standard input")))?;
    Ok(Log::from_bytes(bytes))
}

fn ndjson(signals: &[SignalMessage]) -> io::Result<Vec<u8>> {
    let mut lines = Vec::new();
    for signal in signals {
        serde_json::to_writer(&mut lines, signal)?;
        lines.push(b'\n');
    }
    Ok(lines)
}

fn write_file(path: &Path, contents: io::Result<Vec<u8>>) -> Result<(), CliError> {
    contents
        .and_then(|bytes| write_atomic(path, &bytes))
        .map_err(CliError::write(path))
}
