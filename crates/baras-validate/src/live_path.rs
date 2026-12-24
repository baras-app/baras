//! Writes a log again piece by piece, as the game does, and reads it back live under simulated time. The result has
//! the parse worker's shape, so a live run can be compared with a whole parse or with another live run.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{NaiveDateTime, TimeDelta};
use clap::Args;
use encoding_rs::WINDOWS_1252;

use baras_core::combat_log::LogParser;
use baras_core::worker::ParseWorkerOutput;

use crate::game_path::GamePath;
use crate::isolated::{Error, Workspace, definitions_root, new_output_dir, run_worker, started_at, worker_binary};
use crate::{row_diff, sim_clock};

const TICK_MS: i64 = 100;
const MAX_PIECE: usize = 64 * 1024;

#[derive(Args, Debug)]
pub struct LiveArgs {
    /// Path to combat log file
    #[arg(required_unless_present = "diff")]
    log: Option<PathBuf>,

    /// New folder for out.json, cues.txt and the Parquet files
    #[arg(long, required_unless_present = "diff")]
    out: Option<PathBuf>,

    /// Percent of the log's bytes that exist when it is opened; without it, the first piece
    #[arg(long)]
    open_at: Option<f64>,

    /// Same seed, same pieces
    #[arg(long, default_value_t = 1)]
    seed: u64,

    /// Each line arrives up to this many ms after its own time
    #[arg(long, default_value_t = 0)]
    lag: u64,

    /// Parse worker for the lines that exist when the log is opened; without it, they are read live too
    #[arg(long)]
    worker: Option<PathBuf>,

    /// Folder holding `effects/` and `encounters/` (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,

    /// Compare the Parquet rows of two output folders; exit code 1 when they differ
    #[arg(long, num_args = 2, value_names = ["A", "B"], conflicts_with_all = ["log", "out"])]
    diff: Vec<PathBuf>,
}

pub struct LiveOutput {
    pub summary: ParseWorkerOutput,
    pub cues: Vec<String>,
}

pub fn run(args: LiveArgs) -> Result<(), Error> {
    if let [a, b] = args.diff.as_slice() {
        if row_diff::run(a, b)? {
            std::process::exit(1);
        }
        return Ok(());
    }
    let (Some(log), Some(out)) = (args.log, args.out) else {
        return Err("a log and --out are required".into());
    };
    let work = Workspace::new("live")?;
    new_output_dir(&out)?;
    let definitions = definitions_root(args.definitions.as_deref());

    let bytes = std::fs::read(&log)?;
    let mut random = Random(args.seed);
    let lines = lines_of(&log, &bytes, args.lag, &mut random)?;
    let opened_with = match args.open_at {
        Some(percent) => (bytes.len() as f64 * percent.clamp(0.0, 100.0) / 100.0) as usize,
        None => random.piece().min(bytes.len()),
    };
    let opened_at = lines
        .iter()
        .take_while(|line| line.end <= opened_with)
        .last()
        .or(lines.first())
        .map(|line| line.arrives)
        .ok_or("the log has no complete line")?;
    sim_clock::start(opened_at)?;

    let copy = work.path().join(log.file_name().ok_or("the log has no file name")?);
    let mut growing = GrowingLog {
        file: File::create_new(&copy)?,
        bytes: &bytes,
        written: 0,
    };
    growing.write_to(opened_with)?;

    let parsed = match args.worker {
        Some(worker) => {
            let worker = worker_binary(Some(worker))?;
            Some(run_worker(&worker, &copy, &out, &definitions, &[])?)
        }
        None => None,
    };
    let mut game = GamePath::open(copy, parsed, &out, &definitions, opened_at)?;
    play(&mut game, &mut growing, &lines, opened_at, &mut random)?;

    let output = game.output(lines.iter().filter(|line| line.parsed).count())?;
    std::fs::write(out.join("out.json"), serde_json::to_string(&output.summary)?)?;
    let mut cues = output.cues.join("\n");
    cues.push('\n');
    std::fs::write(out.join("cues.txt"), cues)?;
    Ok(())
}

fn play(
    game: &mut GamePath,
    growing: &mut GrowingLog,
    lines: &[Line],
    opened_at: NaiveDateTime,
    random: &mut Random,
) -> Result<(), Error> {
    let step = TimeDelta::milliseconds(TICK_MS);
    let mut next_tick = opened_at + step;
    let mut next = lines.partition_point(|line| line.end <= growing.written);
    while let Some(line) = lines.get(next) {
        let at = line.arrives;
        while next_tick < at {
            game.advance(next_tick)?;
            next_tick += step;
        }
        next += lines[next..].partition_point(|line| line.arrives <= at);
        let end = lines[next - 1].end;
        // The game's writes do not stop at line ends, but the next line must not be complete before its time
        let reach = match lines.get(next) {
            Some(later) => end + random.below(later.end - end),
            None => growing.bytes.len(),
        };
        while growing.written < reach {
            growing.write_to(reach.min(growing.written + random.piece()))?;
            game.advance(at)?;
        }
        while next_tick <= at {
            next_tick += step;
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// The log being written
// ─────────────────────────────────────────────────────────────────────────────

struct GrowingLog<'a> {
    file: File,
    bytes: &'a [u8],
    written: usize,
}

impl GrowingLog<'_> {
    fn write_to(&mut self, end: usize) -> std::io::Result<()> {
        self.file.write_all(&self.bytes[self.written..end])?;
        self.written = end;
        Ok(())
    }
}

struct Line {
    /// First byte after it
    end: usize,
    arrives: NaiveDateTime,
    parsed: bool,
}

/// The complete lines, numbered as the parse worker does: empty ones do not count. Arrival never goes back
fn lines_of(log: &Path, bytes: &[u8], lag: u64, random: &mut Random) -> Result<Vec<Line>, Error> {
    let started = started_at(log)?;
    let parser = LogParser::for_file(log, started);
    let mut end = 0;
    let mut times: Vec<(usize, Option<NaiveDateTime>)> = Vec::new();
    for raw in bytes.split_inclusive(|b| *b == b'\n') {
        end += raw.len();
        let Some(line) = raw.strip_suffix(b"\n").filter(|line| !line.is_empty()) else {
            continue;
        };
        let (line, _, _) = WINDOWS_1252.decode(line);
        let event = parser.parse_line(times.len() as u64 + 1, &line);
        times.push((end, event.map(|e| e.timestamp)));
    }
    let mut now = times.iter().find_map(|(_, at)| *at).unwrap_or(started);
    Ok(times
        .into_iter()
        .map(|(end, at)| {
            if let Some(at) = at {
                now = now.max(at + TimeDelta::milliseconds(random.below(lag as usize + 1) as i64));
            }
            Line {
                end,
                arrives: now,
                parsed: at.is_some(),
            }
        })
        .collect())
}

/// SplitMix64
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0 to `limit` - 1
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.max(1) as u64) as usize
    }

    /// 1 byte to 64 KB, one in four from the small end so lines are cut up
    fn piece(&mut self) -> usize {
        let largest = match self.below(4) {
            0 => 1 << self.below(17),
            _ => MAX_PIECE,
        };
        1 + self.below(largest)
    }
}
