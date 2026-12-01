use super::*;
use crate::context::{DirectoryIndex, LogAreaCache};
use crate::history::{HISTORY_VERSION, LibraryMeta};
use std::time::{Duration, SystemTime};

const LOG: &str = "combat_2026-11-01_10_00_00_000001.txt";

/// A log-like file with a fixed old mtime, so a lost mtime is visible
fn make_log(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        .unwrap();
    p
}

fn body() -> Vec<u8> {
    b"[19:54:00.825] [@Test Alpha#1002] [] [] [line]\r\n".repeat(500)
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// Compress `LOG` into `archive`, returning the archive path
fn archived(archive: &Path, logs: &Path) -> PathBuf {
    let src = make_log(logs, LOG, &body());
    let dest = archive.join(format!("{LOG}.{EXT}"));
    compress(&src, &dest).unwrap();
    dest
}

// ─────────────────────────────────────────────────────────────────────────────
// Characterization: behavior that must not change
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn compress_then_decompress_roundtrips_bytes_and_mtime() {
    let logs = tempfile::tempdir().unwrap();
    let archive = tempfile::tempdir().unwrap();
    let zst = archived(archive.path(), logs.path());
    let out = logs.path().join("restored.txt");
    decompress(&zst, &out).unwrap();
    assert_eq!(fs::read(&out).unwrap(), body());
    assert_eq!(mtime(&out), mtime(&logs.path().join(LOG)));
    assert_eq!(mtime(&zst), mtime(&logs.path().join(LOG)));
}

#[test]
fn archived_log_reports_original_size_from_frame() {
    let logs = tempfile::tempdir().unwrap();
    let archive = tempfile::tempdir().unwrap();
    let zst = archived(archive.path(), logs.path());
    let a = ArchivedLog::from_path(zst).unwrap();
    assert_eq!(a.filename, LOG);
    assert_eq!(a.original_size, Some(body().len() as u64));
    assert!(a.compressed_size < body().len() as u64);
}

#[test]
fn history_current_matches_header_of_raw_log() {
    let logs = tempfile::tempdir().unwrap();
    let archive = tempfile::tempdir().unwrap();
    let zst = archived(archive.path(), logs.path());
    let raw = fs::metadata(logs.path().join(LOG)).unwrap();
    let header = HistoryHeader {
        version: HISTORY_VERSION,
        character_name: None,
        source_len: raw.len(),
        source_mtime: mtime_secs(&raw),
    };
    assert!(ArchivedLog::from_path(zst).unwrap().history_current(&header));
}

#[test]
fn sweep_partial_removes_zst_tmp_and_restoring_only() {
    let logs = tempfile::tempdir().unwrap();
    let archive = tempfile::tempdir().unwrap();
    fs::write(archive.path().join("a.txt.zst.tmp"), b"x").unwrap();
    fs::write(archive.path().join("b.txt.zst"), b"x").unwrap();
    fs::write(logs.path().join("c.restoring"), b"x").unwrap();
    fs::write(logs.path().join(LOG), b"x").unwrap();
    sweep_partial_in(archive.path(), logs.path());
    assert_eq!(names(archive.path()), vec!["b.txt.zst"]);
    assert_eq!(names(logs.path()), vec![LOG]);
}

#[test]
fn restore_refuses_to_overwrite_existing_log() {
    let logs = tempfile::tempdir().unwrap();
    let archive = tempfile::tempdir().unwrap();
    let zst = archived(archive.path(), logs.path());
    fs::write(logs.path().join(LOG), b"newer").unwrap();
    let (mut directory, mut areas, mut meta) = (DirectoryIndex::new(), LogAreaCache::new(), LibraryMeta::default());
    let mut lib = LibraryMut {
        directory: &mut directory,
        areas: &mut areas,
        meta: &mut meta,
        live: None,
    };
    let err = restore_in(&mut lib, archive.path(), logs.path(), LOG).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(logs.path().join(LOG)).unwrap(), b"newer");
    assert!(zst.exists());
}

// ─────────────────────────────────────────────────────────────────────────────
// Folder resolution
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn default_archive_folder_is_created() {
    let root = tempfile::tempdir().unwrap();
    let default = root.path().join("archive");
    assert_eq!(resolve_archive_dir(None, default.clone()).unwrap(), default);
    assert!(default.is_dir());
}

#[test]
fn missing_custom_archive_folder_is_not_recreated() {
    // An unmounted drive's mount point must not silently become an empty archive
    let root = tempfile::tempdir().unwrap();
    let custom = root.path().join("unmounted/archive");
    let err = resolve_archive_dir(Some(&custom), root.path().join("archive")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert!(!custom.exists());
}

#[test]
fn existing_custom_archive_folder_is_used() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        resolve_archive_dir(Some(root.path()), root.path().join("archive")).unwrap(),
        root.path()
    );
}

#[test]
fn archive_dir_override_reads_env_value() {
    assert_eq!(archive_dir_from_env_value(None), None);
    assert_eq!(archive_dir_from_env_value(Some("".into())), None);
    assert_eq!(
        archive_dir_from_env_value(Some("/mnt/big/archive".into())),
        Some(PathBuf::from("/mnt/big/archive"))
    );
}
