//! `baras.log`: one file, written by the app and by the parse workers it starts

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use jiff::ZonedDateTime;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

/// Set for a worker that the app starts. Without it a worker writes to standard error
pub const LOG_PATH_ENV: &str = "BARAS_LOG_PATH";

/// Turns debug lines on, in the workers too. `RUST_LOG` goes before it
const DEBUG_ENV: &str = "DEBUG_LOGGING";

const MAX_BYTES: u64 = 10 * 1024 * 1024;

const APP_LEVELS: &str = "info";
const APP_DEBUG_LEVELS: &str = "info,app_lib=debug,baras_engine=debug,baras_analysis=debug,baras_core=debug,\
                                baras_overlay=debug,baras_raid_ocr=debug";
/// The fights of a log that is read again are no news
const WORKER_LEVELS: &str = "info,baras_engine=warn";
const WORKER_DEBUG_LEVELS: &str = "info,baras_parse_worker=debug,baras_analysis=debug,baras_core=debug";

pub fn path() -> Option<PathBuf> {
    crate::paths::data_dir().map(|dir| dir.join("baras.log"))
}

// ─────────────────────────────────────────────────────────────────────────────
// Setup
// ─────────────────────────────────────────────────────────────────────────────

/// To the log file and to standard output, or to standard output alone if the file cannot be opened
pub fn init_app() {
    let file = path()
        .ok_or_else(|| io::Error::other("no config directory"))
        .and_then(|path| {
            std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
            LogFile::open(path, MAX_BYTES)
        });
    let (file, problem) = match file {
        Ok(file) => (Some(Arc::new(file)), None),
        Err(e) => (None, Some(e)),
    };
    tracing_subscriber::registry()
        .with(levels(APP_LEVELS, APP_DEBUG_LEVELS))
        .with(file.map(|file| fmt::layer().with_timer(LocalTime).with_ansi(false).with_writer(file)))
        .with(fmt::layer().with_timer(LocalTime).with_writer(io::stdout))
        .init();
    if let Some(e) = problem {
        tracing::error!(error = %e, "Log file not opened, logging to standard output only");
    }
    log_panics();
}

/// The app starts a new file when this one is full, never a worker
pub fn init_worker() {
    let file = std::env::var_os(LOG_PATH_ENV).and_then(|path| append_to(Path::new(&path)).ok());
    let has_file = file.is_some();
    tracing_subscriber::registry()
        .with(levels(WORKER_LEVELS, WORKER_DEBUG_LEVELS))
        .with(file.map(|file| {
            fmt::layer()
                .with_timer(LocalTime)
                .with_ansi(false)
                .with_writer(Arc::new(file))
        }))
        .with((!has_file).then(|| fmt::layer().with_timer(LocalTime).with_writer(io::stderr)))
        .init();
    log_panics();
}

fn levels(normal: &str, debug: &str) -> EnvFilter {
    let is_debug = std::env::var_os(DEBUG_ENV).is_some();
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(if is_debug { debug } else { normal }))
}

/// Like the times in a combat log
struct LocalTime;

impl FormatTime for LocalTime {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(w, "{}", ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%.3f%:z"))
    }
}

/// Release builds abort right after the hook
fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        tracing::error!(
            reason = info.payload_as_str().unwrap_or("unknown"),
            at = info.location().map(tracing::field::display),
            thread = thread.name().unwrap_or("unnamed"),
            "Panicked"
        );
        default_hook(info);
    }));
}

// ─────────────────────────────────────────────────────────────────────────────
// The file
// ─────────────────────────────────────────────────────────────────────────────

/// Every line is one write at the end of the file, so the lines of two processes never mix and none is lost in a crash
struct LogFile {
    path: PathBuf,
    open: Mutex<OpenFile>,
}

struct OpenFile {
    file: File,
    max_bytes: u64,
}

fn append_to(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl LogFile {
    fn open(path: PathBuf, max_bytes: u64) -> io::Result<Self> {
        let file = append_to(&path)?;
        Ok(Self {
            path,
            open: Mutex::new(OpenFile { file, max_bytes }),
        })
    }

    /// The full file becomes `baras.log.1`, in place of the one before
    fn start_new(&self) -> io::Result<File> {
        std::fs::rename(&self.path, self.path.with_extension("log.1"))?;
        append_to(&self.path)
    }
}

impl Write for &LogFile {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        // Asked of the file, because the workers write to it too
        let bytes = open.file.metadata().map_or(0, |meta| meta.len());
        if bytes >= open.max_bytes {
            match self.start_new() {
                Ok(file) => open.file = file,
                // Not tried again on every line
                Err(_) => open.max_bytes += bytes,
            }
        }
        open.file.write(line)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_file_is_kept_once_and_lines_of_others_count() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("baras.log");
        let log = LogFile::open(path.clone(), 10).unwrap();
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();

        (&log).write_all(b"app\n").unwrap();
        append_to(&path).unwrap().write_all(b"worker\n").unwrap();
        (&log).write_all(b"second\n").unwrap();
        assert_eq!(read("baras.log.1"), "app\nworker\n");
        assert_eq!(read("baras.log"), "second\n");

        (&log).write_all(b"more\n").unwrap();
        (&log).write_all(b"third\n").unwrap();
        assert_eq!(read("baras.log.1"), "second\nmore\n");
        assert_eq!(read("baras.log"), "third\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
