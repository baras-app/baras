//! Writes a log again piece by piece, as the game does, and reads it back live under simulated time. The result has
//! the parse worker's shape, so a live run can be compared with a whole parse or with another live run.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{NaiveDateTime, TimeDelta};
use clap::{Args, ValueEnum};
use encoding_rs::WINDOWS_1252;

use baras_core::combat_log::LogParser;
use baras_core::state::ParseWorkerOutput;

use crate::game_path::GamePath;
use crate::isolated::{Error, Workspace, definitions_root, new_output_dir, started_at, worker_binary};
use crate::session_path::SessionPath;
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

    /// What follows the log
    #[arg(long, value_enum, default_value_t = Via::Session)]
    via: Via,

    /// Percent of the log's bytes that exist when it is opened; without it, the first piece
    #[arg(long)]
    open_at: Option<f64>,

    /// Same seed, same pieces
    #[arg(long, default_value_t = 1)]
    seed: u64,

    /// Each line arrives up to this many ms after its own time
    #[arg(long, default_value_t = 0)]
    lag: u64,

    /// Defaults to baras-parse-worker beside this program. Only `--via session` uses it
    #[arg(long)]
    worker: Option<PathBuf>,

    /// Folder holding `effects/` and `encounters/` (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,

    /// Compare the Parquet rows of two output folders; exit code 1 when they differ
    #[arg(long, num_args = 2, value_names = ["A", "B"], conflicts_with_all = ["log", "out"])]
    diff: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Via {
    /// The app's: the parse worker, then `ParsingSession`
    Session,
    /// The library's `Live`, on the `Engine`
    Live,
}

/// A way to follow a growing log. `at` is the game time that has come; an implementation never sees a line early.
pub trait LivePath {
    /// The log as it is now, whatever it holds
    fn open(&mut self, at: NaiveDateTime) -> Result<(), Error>;
    /// The log grew: read all complete lines, then tick
    fn line(&mut self, at: NaiveDateTime) -> Result<(), Error>;
    /// Nothing new, time went on
    fn tick(&mut self, at: NaiveDateTime) -> Result<(), Error>;
    /// Also leaves every Parquet file in the output folder. The caller fills in position and event count
    fn output(&mut self) -> Result<LiveOutput, Error>;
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

    let mut path: Box<dyn LivePath> = match args.via {
        Via::Session => {
            let worker = worker_binary(args.worker)?;
            Box::new(SessionPath::new(copy, out.clone(), worker, definitions)?)
        }
        Via::Live => Box::new(GamePath::new(copy, &out, definitions)),
    };
    path.open(opened_at)?;
    play(path.as_mut(), &mut growing, &lines, opened_at, &mut random)?;

    let mut output = path.output()?;
    output.summary.end_pos = lines.last().map_or(0, |line| line.end as u64);
    output.summary.next_line = lines.len() as u64 + 1;
    output.summary.event_count = lines.iter().filter(|line| line.parsed).count();
    std::fs::write(out.join("out.json"), serde_json::to_string(&output.summary)?)?;
    let mut cues = output.cues.join("\n");
    cues.push('\n');
    std::fs::write(out.join("cues.txt"), cues)?;
    Ok(())
}

fn play(
    path: &mut dyn LivePath,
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
            path.tick(next_tick)?;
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
            path.line(at)?;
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
