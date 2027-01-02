//! Subprocess for historical parsing; a separate process keeps memory fragmentation out of the app.
//! Usage: baras-parse-worker <file_path> <session_id> <output_dir> [definitions_dir] [--summary-only]
//!        baras-parse-worker --backfill <log_dir> [definitions_dir] [--stale-only] [--skip-cloud]

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backfill;

use baras_analysis::storage::{FightRecorder, FightRows};
use baras_core::history::entry_before;
use baras_core::log_folder::parse_log_filename;
use baras_core::worker::ParseWorkerOutput;
use baras_engine::log::{LogDate, LogParser, LogPosition, without_ending};
use baras_engine::{Checkpoint, CombatEvent, Encounters, Engine, Opening, TimerScope};
use encoding_rs::WINDOWS_1252;
use memchr::memchr_iter;
use memmap2::Mmap;
use rayon::prelude::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tracing_subscriber::filter::EnvFilter;

fn init_logging() {
    let filter = EnvFilter::builder()
        .with_default_directive(tracing::Level::INFO.into())
        .from_env_lossy();

    if let Ok(path) = std::env::var("BARAS_LOG_PATH")
        && let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path)
    {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(true)
            .with_ansi(false)
            .with_writer(file)
            .init();
        return;
    }

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_writer(std::io::stderr)
        .init();
}

fn main() {
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--build-id") {
        println!("{}", env!("BARAS_DEV_BUILD_ID"));
        return;
    }
    init_logging();
    // The app discards stderr, so panic text goes to the log too
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(%info, "Parse worker panicked");
        default_hook(info);
    }));

    let raw_args: Vec<String> = std::env::args().collect();

    if raw_args.get(1).is_some_and(|a| a == "--backfill") {
        let stale_only = raw_args.iter().any(|a| a == "--stale-only");
        let skip_cloud = raw_args.iter().any(|a| a == "--skip-cloud");
        let positional: Vec<&String> = raw_args.iter().skip(2).filter(|a| !a.starts_with("--")).collect();
        let Some(log_dir) = positional.first() else {
            eprintln!("Usage: baras-parse-worker --backfill <log_dir> [definitions_dir] [--stale-only] [--skip-cloud]");
            std::process::exit(1);
        };
        let defs = positional.get(1).map(PathBuf::from);
        if let Err(e) = backfill::run(Path::new(log_dir), defs.as_deref(), stale_only, skip_cloud) {
            eprintln!("Backfill failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let summary_only = raw_args.iter().any(|a| a == "--summary-only");
    let args: Vec<String> = raw_args.into_iter().filter(|a| !a.starts_with("--")).collect();
    if args.len() < 4 {
        tracing::error!(
            "Usage: baras-parse-worker <file_path> <session_id> <output_dir> [definitions_dir] [--summary-only]"
        );
        std::process::exit(1);
    }

    let file_path = PathBuf::from(&args[1]);
    let output_dir = PathBuf::from(&args[3]);
    let definitions_dir = args.get(4).map(PathBuf::from);

    if let Err(e) = fs::create_dir_all(&output_dir) {
        tracing::error!(error = %e, "Failed to create output dir");
        std::process::exit(1);
    }

    let encounters = baras_core::definitions::encounters(definitions_dir.as_deref()).with_scope(TimerScope::ForPhases);
    if encounters.areas().is_empty() {
        tracing::warn!("No encounter definitions");
    }

    let timer = std::time::Instant::now();

    match parse_file(&file_path, &output_dir, encounters, summary_only) {
        Ok(mut output) => {
            output.elapsed_ms = timer.elapsed().as_millis();

            // A closed pipe means the app is gone
            if let Ok(json) = serde_json::to_string(&output) {
                let _ = writeln!(std::io::stdout(), "{json}");
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "Parse error");
            std::process::exit(1);
        }
    }
}

/// A log written to in the last few minutes may still be open in the game
fn is_being_written(path: &Path) -> bool {
    const RECENT: std::time::Duration = std::time::Duration::from_secs(300);
    fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < RECENT))
}

fn parse_file(
    file_path: &Path,
    output_dir: &Path,
    encounters: Encounters,
    summary_only: bool,
) -> Result<ParseWorkerOutput, String> {
    let date_stamp = file_path
        .file_name()
        .and_then(|f| f.to_str())
        .and_then(parse_log_filename)
        .map(|(_, dt)| dt)
        .ok_or("Invalid log filename")?;

    let file = fs::File::open(file_path).map_err(|e| format!("Failed to open file: {}", e))?;
    let mmap = unsafe { Mmap::map(&file).map_err(|e| format!("Failed to mmap: {}", e))? };
    let bytes = mmap.as_ref();

    let mut line_ranges: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for end in memchr_iter(b'\n', bytes) {
        if !without_ending(&bytes[start..end]).is_empty() {
            line_ranges.push((start, end));
        }
        start = end + 1;
    }
    // Summary-only has no live parser to go on from the checkpoint, so it reads an unterminated last line and closes an
    // open fight itself. Not for a log the game may still be writing.
    let reads_to_end = summary_only && !is_being_written(file_path);
    if reads_to_end && start < bytes.len() {
        line_ranges.push((start, bytes.len()));
    }

    let parser = LogParser::for_file(file_path, date_stamp);
    let mut events: Vec<CombatEvent> = line_ranges
        .par_iter()
        .enumerate()
        .filter_map(|(idx, &(start, end))| {
            let (line, _, _) = WINDOWS_1252.decode(&bytes[start..end]);
            parser.parse_line(idx as u64 + 1, &line)
        })
        .collect();

    // Rejected lines are rare: find them in a second pass only when some were dropped
    if events.len() < line_ranges.len() {
        let mut dropped = baras_engine::log::UnreadLines::default();
        for (idx, &(start, end)) in line_ranges.iter().enumerate() {
            let (line, _, _) = WINDOWS_1252.decode(&bytes[start..end]);
            if parser.parse_line(idx as u64 + 1, &line).is_none() {
                dropped.record(file_path, idx as u64 + 1, &line);
            }
        }
        dropped.report(file_path);
    }

    let mut engine = Engine::new().with_encounters(encounters);

    if let Some((previous, entry)) = entry_before(file_path, &events) {
        events.splice(0..0, entry);
        engine.set_resumed_from(previous);
    }
    let event_count = events.len();

    let log_started = LogDate::Started(date_stamp).started_at(bytes);
    let position = |line: u64| {
        let after_last = line_ranges.last().map_or(0, |(_, end)| end + 1);
        let byte = line_ranges
            .get((line as usize).saturating_sub(1))
            .map_or(after_last, |(start, _)| *start);
        LogPosition {
            byte: byte as u64,
            line,
        }
    };
    let output_dir = (!summary_only).then_some(output_dir);
    let checkpoint = run(&mut engine, events, output_dir, |engine, opening, line| {
        engine.checkpoint(opening, position(line), log_started)
    });
    if reads_to_end {
        engine.finish();
    }

    let mut output = ParseWorkerOutput::of(&engine, event_count);
    output.checkpoint = checkpoint;
    Ok(output)
}

/// Writes a Parquet file per pull that ended into `output_dir`, if there is one. Returns the checkpoint after the last of
/// them; `checkpoint` makes one from the number of the line to go on from.
fn run(
    engine: &mut Engine,
    events: Vec<CombatEvent>,
    output_dir: Option<&Path>,
    checkpoint: impl Fn(&Engine, Opening, u64) -> Checkpoint,
) -> Option<Checkpoint> {
    let Some(output_dir) = output_dir else {
        for event in events {
            engine.push(event);
        }
        return None;
    };

    let mut recorder = FightRecorder::new(0, None);
    let mut last_pull = None;
    // The files are independent: each is encoded on the rayon pool, idle now, while the engine goes on
    rayon::in_place_scope(|scope| {
        let write = |pull: FightRows| {
            scope.spawn(move |_| {
                if let Err(e) = pull.write(output_dir) {
                    tracing::error!(error = %e, "Pull not saved");
                }
            });
        };
        for event in events {
            let line_number = event.line_number;
            let step = engine.push(event);
            if let Some(closed) = step.closed {
                let line = match closed.opening {
                    Opening::NextLine => line_number + 1,
                    Opening::ThisLine { .. } => line_number,
                };
                last_pull = Some(checkpoint(engine, closed.opening, line));
            }
            if let Some(pull) = recorder.record(engine, &step) {
                write(pull);
            }
        }
    });
    last_pull
}
