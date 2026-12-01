//! Moving the archive to another folder. Each file is moved on its own and
//! the original is removed only once its copy is complete, so an interrupted
//! move leaves every archive whole in one folder or the other.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use baras_types::history::ArchiveMoveReport;

use super::archive::EXT;

/// Why a folder can't hold the archive, or Ok. Paths are compared resolved
/// where they exist, so `..` or a symlink can't slip one inside another.
pub fn validate_archive_dir(new: &Path, current: &Path, log_dir: &Path, data_dir: &Path) -> Result<(), String> {
    let resolve = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let new = resolve(new);
    if new == resolve(current) {
        return Err("That folder already holds the archive".into());
    }
    if new.starts_with(resolve(log_dir)) {
        return Err("The archive can't be inside the combat log folder".into());
    }
    if new.starts_with(resolve(data_dir)) {
        return Err("The archive can't be inside BARAS's parsed-data folder".into());
    }
    Ok(())
}

/// Move every `.zst` from `from` into `to`. Returns each (old, new) path
/// moved, for re-keying indexes, and the report.
pub fn move_archives(from: &Path, to: &Path) -> (Vec<(PathBuf, PathBuf)>, ArchiveMoveReport) {
    let mut report = ArchiveMoveReport {
        from: from.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut moved = Vec::new();
    let Ok(read) = fs::read_dir(from) else {
        return (moved, report);
    };
    let sources: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some(EXT))
        .collect();
    if sources.is_empty() {
        return (moved, report);
    }
    if let Err(e) = fs::create_dir_all(to) {
        tracing::warn!(dir = %to.display(), error = %e, "Cannot create archive folder");
        report.failed = sources.iter().map(|p| file_name(p)).collect();
        return (moved, report);
    }
    for src in sources {
        let name = file_name(&src);
        let dest = to.join(&name);
        if dest.exists() {
            report.skipped.push(name);
            continue;
        }
        // Same filesystem: an atomic rename. Another drive: copy, then remove
        let result = fs::rename(&src, &dest).or_else(|_| copy_replace(&src, &dest));
        match result {
            Ok(()) => {
                report.moved += 1;
                moved.push((src, dest));
            }
            Err(e) => {
                tracing::warn!(path = %src.display(), error = %e, "Failed to move archive");
                report.failed.push(name);
            }
        }
    }
    (moved, report)
}

/// Copy `src` to `dest` across filesystems, keeping its mtime, then remove
/// `src`. The copy lands under a temp name and is checked for size before it
/// takes `dest`'s name; on any failure `src` stays and nothing is left at
/// `dest`.
pub fn copy_replace(src: &Path, dest: &Path) -> io::Result<()> {
    copy_replace_with(src, dest, |from, to| fs::copy(from, to))
}

/// `copy_replace` with the byte copy supplied, so tests can cut it short
pub(crate) fn copy_replace_with(
    src: &Path,
    dest: &Path,
    copy: impl FnOnce(&Path, &Path) -> io::Result<u64>,
) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    let tmp = dest.with_extension(format!("{EXT}.tmp"));
    let result = (|| {
        copy(src, &tmp)?;
        let out = File::options().write(true).open(&tmp)?;
        out.sync_all()?;
        out.set_modified(meta.modified()?)?;
        let copied = out.metadata()?.len();
        if copied != meta.len() {
            return Err(io::Error::other(format!("copied {copied} of {} bytes", meta.len())));
        }
        fs::rename(&tmp, dest)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // The archive is whole at `dest` now; a stuck original is only a duplicate
    if let Err(e) = fs::remove_file(src) {
        tracing::warn!(path = %src.display(), error = %e, "Moved archive, but could not remove the original");
    }
    Ok(())
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    const OLD: SystemTime = SystemTime::UNIX_EPOCH;

    fn old_mtime() -> SystemTime {
        OLD + Duration::from_secs(1_700_000_000)
    }

    fn zst(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, bytes).unwrap();
        File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(old_mtime())
            .unwrap();
        p
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn move_archives_moves_all_and_keeps_mtime() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        for n in ["a.txt.zst", "b.txt.zst", "c.txt.zst"] {
            zst(from.path(), n, n.as_bytes());
        }
        let (pairs, report) = move_archives(from.path(), to.path());
        assert_eq!(report.moved, 3);
        assert!(report.skipped.is_empty() && report.failed.is_empty());
        assert_eq!(pairs.len(), 3);
        assert!(names(from.path()).is_empty());
        for n in ["a.txt.zst", "b.txt.zst", "c.txt.zst"] {
            let p = to.path().join(n);
            assert_eq!(fs::read(&p).unwrap(), n.as_bytes());
            assert_eq!(fs::metadata(&p).unwrap().modified().unwrap(), old_mtime());
            assert!(pairs.contains(&(from.path().join(n), p)));
        }
        assert_eq!(report.from, from.path().to_string_lossy());
    }

    #[test]
    fn move_archives_skips_existing_destination() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        zst(from.path(), "a.txt.zst", b"source");
        zst(to.path(), "a.txt.zst", b"already here");
        let (pairs, report) = move_archives(from.path(), to.path());
        assert!(pairs.is_empty());
        assert_eq!(report.moved, 0);
        assert_eq!(report.skipped, vec!["a.txt.zst".to_string()]);
        assert_eq!(fs::read(from.path().join("a.txt.zst")).unwrap(), b"source");
        assert_eq!(fs::read(to.path().join("a.txt.zst")).unwrap(), b"already here");
    }

    #[test]
    fn move_archives_ignores_non_zst() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        fs::write(from.path().join("notes.txt"), b"x").unwrap();
        let (_, report) = move_archives(from.path(), to.path());
        assert_eq!(report.moved, 0);
        assert_eq!(names(from.path()), vec!["notes.txt"]);
        assert!(names(to.path()).is_empty());
    }

    #[test]
    fn move_archives_creates_destination() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        zst(from.path(), "a.txt.zst", b"x");
        let dest = to.path().join("new/archive");
        let (_, report) = move_archives(from.path(), &dest);
        assert_eq!(report.moved, 1);
        assert!(dest.join("a.txt.zst").exists());
    }

    #[test]
    fn copy_replace_copies_and_removes_source() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let src = zst(from.path(), "a.txt.zst", &[7u8; 100_000]);
        let dest = to.path().join("a.txt.zst");
        copy_replace(&src, &dest).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(&dest).unwrap(), vec![7u8; 100_000]);
        assert_eq!(fs::metadata(&dest).unwrap().modified().unwrap(), old_mtime());
        assert_eq!(names(to.path()), vec!["a.txt.zst"]);
    }

    #[test]
    fn copy_replace_size_mismatch_keeps_source() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let src = zst(from.path(), "a.txt.zst", &[7u8; 1000]);
        let dest = to.path().join("a.txt.zst");
        // A copy cut short (full disk, yanked drive) writes fewer bytes
        let truncated = |_: &Path, tmp: &Path| fs::write(tmp, [7u8; 10]).map(|_| 10);
        assert!(copy_replace_with(&src, &dest, truncated).is_err());
        assert_eq!(fs::read(&src).unwrap(), vec![7u8; 1000]);
        assert!(names(to.path()).is_empty(), "no partial destination left behind");
    }

    #[test]
    fn copy_replace_copy_error_keeps_source() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let src = zst(from.path(), "a.txt.zst", b"data");
        let dest = to.path().join("a.txt.zst");
        let failing = |_: &Path, tmp: &Path| {
            fs::write(tmp, b"da")?;
            Err(std::io::Error::other("disk full"))
        };
        assert!(copy_replace_with(&src, &dest, failing).is_err());
        assert!(src.exists());
        assert!(names(to.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn copy_replace_counts_complete_copy_when_source_cannot_be_removed() {
        use std::os::unix::fs::PermissionsExt;
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let src = zst(from.path(), "a.txt.zst", b"data");
        let dest = to.path().join("a.txt.zst");
        // A read-only folder: its files can be read but not removed
        fs::set_permissions(from.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let result = copy_replace(&src, &dest);
        fs::set_permissions(from.path(), fs::Permissions::from_mode(0o755)).unwrap();
        result.unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"data");
    }

    #[test]
    fn validate_rejects_log_dir_data_dir_nested_and_same() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        let (logs, data, current) = (r.join("logs"), r.join("data"), r.join("archive"));
        let ok = |p: PathBuf| validate_archive_dir(&p, &current, &logs, &data);
        assert!(ok(logs.clone()).is_err());
        assert!(ok(logs.join("sub")).is_err());
        assert!(ok(data.join("x")).is_err());
        assert!(ok(current.clone()).is_err());
        assert!(ok(r.join("elsewhere")).is_ok());
    }

    #[test]
    fn validate_allows_parent_of_log_dir() {
        // The watcher and index only look inside the log folder itself
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        let logs = r.join("swtor/CombatLogs");
        assert!(validate_archive_dir(&r.join("swtor"), &r.join("archive"), &logs, &r.join("data")).is_ok());
        assert!(validate_archive_dir(&logs, &r.join("archive"), &logs, &r.join("data")).is_err());
    }
}
