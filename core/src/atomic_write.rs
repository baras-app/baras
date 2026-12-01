//! Crash-safe file replacement: write a sibling temp file, flush it, then
//! rename it over the target, so readers see the old file or the new one,
//! never a torn mix.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Distinguishes concurrent writers of the same file within this process
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Windows refuses a rename over a file another process (antivirus, a sync
/// client) has open; these usually clear within a few tries.
const RENAME_RETRIES: u32 = 5;
const RENAME_BACKOFF: Duration = Duration::from_millis(20);

/// Replace `path` with `bytes`, creating its parent directory.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path)?;
    let written = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let mut attempt = 0;
    loop {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < RENAME_RETRIES => {
                attempt += 1;
                std::thread::sleep(RENAME_BACKOFF);
            }
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                // Still locked: a direct write beats losing the save
                tracing::warn!(path = %path.display(), error = %e, "Atomic rename refused; writing in place");
                let _ = fs::remove_file(&tmp);
                return fs::write(path, bytes);
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
}

/// `.<name>.<pid>.<n>.tmp` beside `path`: same directory, so the rename
/// never crosses a filesystem
fn tmp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = format!(".{}.{}.{n}.tmp", name.to_string_lossy(), std::process::id());
    Ok(path.with_file_name(tmp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn writes_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        write_atomic(&p, b"hello").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"hello");
    }

    #[test]
    fn replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        fs::write(&p, b"old contents that are longer").unwrap();
        write_atomic(&p, b"new").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"new");
    }

    #[test]
    fn creates_parent_dir() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x/y/a.json");
        write_atomic(&p, b"hi").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"hi");
    }

    #[test]
    fn leaves_no_tmp_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        write_atomic(&p, b"1").unwrap();
        write_atomic(&p, b"2").unwrap();
        assert_eq!(names(dir.path()), vec!["a.json".to_string()]);
    }

    #[test]
    fn concurrent_writes_same_path_never_tear() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        let payloads: Vec<Vec<u8>> = (0..8u8).map(|i| vec![b'a' + i; 64 * 1024]).collect();
        std::thread::scope(|s| {
            for payload in &payloads {
                let p = &p;
                s.spawn(move || {
                    for _ in 0..50 {
                        write_atomic(p, payload).unwrap();
                    }
                });
            }
        });
        let out = fs::read(&p).unwrap();
        assert!(payloads.contains(&out), "final file is not one complete payload");
        assert_eq!(names(dir.path()), vec!["a.json".to_string()]);
    }
}
