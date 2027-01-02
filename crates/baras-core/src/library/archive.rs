//! Cold storage for logs: zstd-compressed copies under
//! `<archive dir>/<filename>.zst`. History JSON and notes stay, so archived pulls remain listed. The
//! archive keeps the original mtime and pledges the length in the frame header, so the history header
//! written from the raw log still describes it and a backfill can tell current from stale without
//! decompressing.

use baras_engine::shown;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use baras_engine::log::{LogContents, LogDate, LogEntry, LogError};
use baras_types::history::ArchiveReport;

use super::LibraryMut;
use crate::history::{HistoryHeader, mtime_secs};

/// Combat logs are repetitive text; this level roughly matches 9 on size at
/// half the time, and an archive is a one-off.
const LEVEL: i32 = 6;
pub(super) const EXT: &str = "zst";

static ARCHIVE_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

pub const ARCHIVE_DIR_ENV: &str = "BARAS_ARCHIVE_DIR";

pub fn set_archive_dir_from_env() {
    if let Some(dir) = archive_dir_from_env_value(std::env::var_os(ARCHIVE_DIR_ENV)) {
        set_archive_dir(Some(dir));
    }
}

fn archive_dir_from_env_value(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn set_archive_dir(dir: Option<PathBuf>) {
    let dir = dir.filter(|_| crate::paths::environment().is_none());
    *ARCHIVE_DIR.write().unwrap_or_else(|p| p.into_inner()) = dir;
}

pub fn default_archive_path() -> PathBuf {
    crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("archive")
}

pub fn archive_path() -> PathBuf {
    ARCHIVE_DIR
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or_else(default_archive_path)
}

pub fn archive_reachable() -> bool {
    archive_path().is_dir()
}

pub fn archive_dir() -> io::Result<PathBuf> {
    let custom = ARCHIVE_DIR.read().unwrap_or_else(|p| p.into_inner()).clone();
    resolve_archive_dir(custom.as_deref(), default_archive_path())
}

/// The default folder is created on demand. A folder the user chose must
/// already exist (moving archives there creates it): recreating it would put
/// archives on the wrong disk when its drive is not mounted.
fn resolve_archive_dir(custom: Option<&Path>, default: PathBuf) -> io::Result<PathBuf> {
    match custom {
        Some(dir) if dir.is_dir() => Ok(dir.to_path_buf()),
        Some(dir) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("archive folder {} is not available", shown(dir)),
        )),
        None => {
            fs::create_dir_all(&default)?;
            Ok(default)
        }
    }
}

pub struct ArchivedLog {
    pub filename: String,
    pub path: PathBuf,
    pub compressed_size: u64,
    pub original_size: Option<u64>,
    pub mtime: i64,
}

impl ArchivedLog {
    fn from_path(path: PathBuf) -> Option<Self> {
        if path.extension().and_then(|x| x.to_str()) != Some(EXT) {
            return None;
        }
        let filename = path.file_stem()?.to_str()?.to_owned();
        let meta = fs::metadata(&path).ok()?;
        let original_size = frame_content_size(&path);
        Some(ArchivedLog {
            filename,
            compressed_size: meta.len(),
            original_size,
            mtime: mtime_secs(&meta),
            path,
        })
    }

    pub fn history_current(&self, header: &HistoryHeader) -> bool {
        self.original_size.is_some_and(|len| header.matches(len, self.mtime))
    }

    pub fn contents(&self) -> Result<LogContents, LogError> {
        let date = LogDate::find(None, Some(&self.filename))?;
        let log = File::open(&self.path)
            .and_then(zstd::stream::Decoder::new)
            .map_err(|e| LogError::Open(self.path.clone(), e))?;
        LogContents::from_reader(log, date)
    }

    /// Keeps the archive's mtime, so a history written from the copy has the original's header.
    pub fn extract(&self, dir: &Path) -> io::Result<PathBuf> {
        let dest = dir.join(&self.filename);
        decompress(&self.path, &dest)?;
        Ok(dest)
    }
}

/// `.zst.tmp` in the archive and `.restoring` in `log_dir`. Call at startup, before any archive or restore.
pub fn sweep_partial(log_dir: &Path) {
    if let Ok(dir) = archive_dir() {
        sweep_partial_in(&dir, log_dir);
    }
}

fn sweep_partial_in(archive: &Path, log_dir: &Path) {
    let stray = |dir: PathBuf, ext: &str| {
        let Ok(read) = fs::read_dir(dir) else { return };
        for e in read.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) == Some(ext) && fs::remove_file(&path).is_ok() {
                tracing::info!(path = %shown(&path), "Removed partial file");
            }
        }
    };
    stray(archive.to_path_buf(), "tmp");
    stray(log_dir.to_path_buf(), "restoring");
}

pub fn archived_log(filename: &str) -> Option<ArchivedLog> {
    ArchivedLog::from_path(archive_dir().ok()?.join(format!("{filename}.{EXT}")))
}

fn frame_content_size(path: &Path) -> Option<u64> {
    use std::io::Read;
    let mut head = [0u8; 32];
    let n = File::open(path).ok()?.read(&mut head).ok()?;
    zstd::zstd_safe::get_frame_content_size(&head[..n]).ok().flatten()
}

pub fn archived_logs() -> Vec<ArchivedLog> {
    archive_dir().map(|dir| archived_logs_in(&dir)).unwrap_or_default()
}

fn archived_logs_in(dir: &Path) -> Vec<ArchivedLog> {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) => {
            crate::paths::warn_unless_missing(dir, &e);
            return Vec::new();
        }
    };
    read.flatten()
        .filter_map(|e| ArchivedLog::from_path(e.path()))
        .collect()
}

/// Compression is slow and needs no index, so it runs without the library locks; `commit` swaps under them.
pub struct Compressed {
    pub src: PathBuf,
    dest: PathBuf,
    before: u64,
    after: u64,
}

pub fn compress_log(path: &Path) -> io::Result<Compressed> {
    let filename = path
        .file_name()
        .and_then(|f| f.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "log has no filename"))?;
    let dest = archive_dir()?.join(format!("{filename}.{EXT}"));
    let (before, after) = compress(path, &dest)?;
    Ok(Compressed {
        src: path.to_path_buf(),
        dest,
        before,
        after,
    })
}

/// The live log and favorites are refused: the copy is dropped and the original kept.
pub fn commit(lib: &mut LibraryMut<'_>, c: Compressed, report: &mut ArchiveReport) {
    let Some(filename) = lib.removable(&c.src) else {
        let _ = fs::remove_file(&c.dest);
        report.failed.push(c.src.to_string_lossy().into_owned());
        return;
    };
    if let Err(e) = fs::remove_file(&c.src) {
        tracing::warn!(path = %shown(&c.src), error = %e, "Failed to remove archived log");
        let _ = fs::remove_file(&c.dest);
        report.failed.push(c.src.to_string_lossy().into_owned());
        return;
    }
    report.archived += 1;
    report.bytes_before += c.before;
    report.bytes_after += c.after;
    let contents = lib.logs.folder.get(&c.src).and_then(|log| log.contents.clone());
    match contents.filter(|contents| contents.size == c.before) {
        Some(contents) => lib.logs.archived.insert(filename.to_owned(), contents),
        None => lib.logs.archived.remove(filename),
    };
    lib.forget(&c.src, filename);
}

pub fn restore(lib: &mut LibraryMut<'_>, log_dir: &Path, filename: &str) -> io::Result<PathBuf> {
    restore_in(lib, &archive_dir()?, log_dir, filename)
}

fn restore_in(lib: &mut LibraryMut<'_>, archive: &Path, log_dir: &Path, filename: &str) -> io::Result<PathBuf> {
    let src = archive.join(format!("{filename}.{EXT}"));
    let dest = log_dir.join(filename);
    if dest.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "log already in directory"));
    }
    decompress(&src, &dest)?;
    if let Err(e) = fs::remove_file(&src) {
        tracing::warn!(path = %shown(&src), error = %e, "Archive of a restored log not removed");
    }
    let contents = lib.logs.archived.remove(filename);
    if let Some(mut log) = LogEntry::at(&dest) {
        log.contents = contents;
        lib.logs.folder.put(log);
    }
    Ok(dest)
}

fn decompress(src: &Path, dest: &Path) -> io::Result<()> {
    let mtime = fs::metadata(src)?.modified()?;
    let tmp = dest.with_extension("restoring");
    let result = (|| {
        let mut out = BufWriter::new(File::create(&tmp)?);
        zstd::stream::copy_decode(BufReader::new(File::open(src)?), &mut out)?;
        let out = out.into_inner().map_err(|e| e.into_error())?;
        out.set_modified(mtime)?;
        fs::rename(&tmp, dest)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn compress(src: &Path, dest: &Path) -> io::Result<(u64, u64)> {
    let meta = fs::metadata(src)?;
    let tmp = dest.with_extension("zst.tmp");
    let result = (|| {
        // Pledging the size puts it in the frame header, so the Library can
        // show what an archive saved without decompressing it
        let mut enc = zstd::stream::Encoder::new(BufWriter::new(File::create(&tmp)?), LEVEL)?;
        enc.set_pledged_src_size(Some(meta.len()))?;
        enc.include_contentsize(true)?;
        io::copy(&mut BufReader::new(File::open(src)?), &mut enc)?;
        let out = enc.finish()?.into_inner().map_err(|e| e.into_error())?;
        out.set_modified(meta.modified()?)?;
        fs::rename(&tmp, dest)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let after = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    Ok((meta.len(), after))
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
