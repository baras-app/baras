use super::*;
use std::time::{Duration, SystemTime};

pub(super) fn write_log(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    p
}

const A: &str = "combat_2026-11-01_10_00_00_000001.txt";
const B: &str = "combat_2026-11-01_11_00_00_000001.txt";

#[test]
fn build_index_cached_skips_save_when_all_hit() {
    let logs = tempfile::tempdir().unwrap();
    let cfg = tempfile::tempdir().unwrap();
    let cache = cfg.path().join("directory_cache.json");
    write_log(logs.path(), A, "");
    write_log(logs.path(), B, "");
    DirectoryIndex::build_index_cached(logs.path(), &cache).unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(&cache)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let index = DirectoryIndex::build_index_cached(logs.path(), &cache).unwrap();
    assert_eq!(index.len(), 2);
    assert_eq!(fs::metadata(&cache).unwrap().modified().unwrap(), old);
}

#[test]
fn build_index_cached_saves_when_a_file_is_gone() {
    let logs = tempfile::tempdir().unwrap();
    let cfg = tempfile::tempdir().unwrap();
    let cache = cfg.path().join("directory_cache.json");
    write_log(logs.path(), A, "");
    let b = write_log(logs.path(), B, "");
    DirectoryIndex::build_index_cached(logs.path(), &cache).unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(&cache)
        .unwrap()
        .set_modified(old)
        .unwrap();
    fs::remove_file(b).unwrap();
    DirectoryIndex::build_index_cached(logs.path(), &cache).unwrap();
    assert_ne!(fs::metadata(&cache).unwrap().modified().unwrap(), old);
}

// ─────────────────────────────────────────────────────────────────────────────
// Characterization: behavior that must not change
// ─────────────────────────────────────────────────────────────────────────────

const ALPHA: &str = "[19:54:00.825] [@Test Alpha#1002|(1.00,2.00,3.00,4.00)|(440917/440917)] [] [] [DisciplineChanged {836045448953665}: Sentinel {16141154905109553504}/Watchman {2031339142381614}]\r\n";
const BRAVO: &str = "[19:54:00.824] [@Test Bravo#1001|(5.00,6.00,7.00,8.00)|(485275/485275)] [] [] [DisciplineChanged {836045448953665}: Shadow {16141082698337403481}/Kinetic Combat {2031339142381622}]\r\n";

fn cached(dir: &Path) -> (tempfile::TempDir, DirectoryIndex) {
    let cfg = tempfile::tempdir().unwrap();
    let index = DirectoryIndex::build_index_cached(dir, &cfg.path().join("c.json")).unwrap();
    (cfg, index)
}

fn names(index: &DirectoryIndex) -> Vec<String> {
    let mut v: Vec<_> = index.entries().iter().map(|e| e.filename.clone()).collect();
    v.sort();
    v
}

#[test]
fn build_index_cached_lists_combat_logs_only() {
    let logs = tempfile::tempdir().unwrap();
    write_log(logs.path(), A, ALPHA);
    write_log(logs.path(), "other.txt", ALPHA);
    write_log(logs.path(), "combat_2026-11-01_10_00_00_000001.txt.zst", "");
    let (_c, index) = cached(logs.path());
    assert_eq!(names(&index), vec![A.to_string()]);
}

#[test]
fn build_index_cached_reads_character() {
    let logs = tempfile::tempdir().unwrap();
    write_log(logs.path(), A, ALPHA);
    let (_c, index) = cached(logs.path());
    assert_eq!(index.entries()[0].character_name.as_deref(), Some("Test Alpha"));
}

#[test]
fn remove_file_drops_entry() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, ALPHA);
    write_log(logs.path(), B, ALPHA);
    let (_c, mut index) = cached(logs.path());
    index.remove_file(&a);
    assert_eq!(names(&index), vec![B.to_string()]);
}

#[test]
fn newest_file_is_latest_by_name() {
    let logs = tempfile::tempdir().unwrap();
    write_log(logs.path(), B, ALPHA);
    write_log(logs.path(), A, ALPHA);
    let (_c, index) = cached(logs.path());
    assert_eq!(index.newest_file().unwrap().filename, B);
}

#[test]
fn newest_file_skips_names_without_a_date() {
    let logs = tempfile::tempdir().unwrap();
    write_log(logs.path(), A, ALPHA);
    let b = write_log(logs.path(), B, ALPHA);
    write_log(logs.path(), "combat_raid night.txt", ALPHA);
    let (index, newest) = DirectoryIndex::build_index_newest(logs.path()).unwrap();
    assert_eq!(newest, Some(b));
    assert_eq!(index.len(), 1);
}

#[test]
fn session_numbers_count_per_character_and_day() {
    let logs = tempfile::tempdir().unwrap();
    write_log(logs.path(), A, ALPHA);
    write_log(logs.path(), B, ALPHA);
    let (_c, index) = cached(logs.path());
    let mut sessions: Vec<_> = index.entries().iter().map(|e| e.session_number).collect();
    sessions.sort();
    assert_eq!(sessions, vec![1, 2]);
}

// ─────────────────────────────────────────────────────────────────────────────
// Duplicate events and narrow refreshes
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn add_file_twice_keeps_session_number() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, ALPHA);
    let mut index = DirectoryIndex::new();
    assert!(index.add_file(&a));
    let first = index.file_metadata(&a).unwrap().session_number;
    assert!(!index.add_file(&a));
    assert_eq!(index.file_metadata(&a).unwrap().session_number, first);
    assert_eq!(index.len(), 1);
    let b = write_log(logs.path(), B, ALPHA);
    assert!(index.add_file(&b));
    assert_eq!(index.file_metadata(&b).unwrap().session_number, first + 1);
}

#[test]
fn add_file_twice_updates_size() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, ALPHA);
    let mut index = DirectoryIndex::new();
    index.add_file(&a);
    let before = index.file_metadata(&a).unwrap().file_size;
    fs::write(&a, format!("{ALPHA}{ALPHA}")).unwrap();
    index.add_file(&a);
    assert!(index.file_metadata(&a).unwrap().file_size > before);
}

#[test]
fn refresh_missing_character_only_touches_given_path() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let b = write_log(logs.path(), B, "");
    let (_c, mut index) = cached(logs.path());
    fs::write(&a, ALPHA).unwrap();
    fs::write(&b, BRAVO).unwrap();
    assert!(index.refresh_missing_character(&a));
    assert_eq!(
        index.file_metadata(&a).unwrap().character_name.as_deref(),
        Some("Test Alpha")
    );
    assert_eq!(index.file_metadata(&b).unwrap().character_name, None);
    assert!(index.file_metadata(&b).unwrap().is_empty);
}

#[test]
fn refresh_file_size_updates_one_entry() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, ALPHA);
    let b = write_log(logs.path(), B, ALPHA);
    let (_c, mut index) = cached(logs.path());
    let size = index.file_metadata(&b).unwrap().file_size;
    fs::write(&a, format!("{ALPHA}{ALPHA}")).unwrap();
    fs::write(&b, format!("{ALPHA}{ALPHA}")).unwrap();
    index.refresh_file_size(&a);
    assert_eq!(index.file_metadata(&a).unwrap().file_size, 2 * ALPHA.len() as u64);
    assert_eq!(index.file_metadata(&b).unwrap().file_size, size);
}

#[test]
fn refresh_file_sizes_updates_every_entry() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let b = write_log(logs.path(), B, "");
    let (_c, mut index) = cached(logs.path());
    fs::write(&a, ALPHA).unwrap();
    fs::write(&b, ALPHA).unwrap();
    index.refresh_file_sizes();
    for p in [&a, &b] {
        let e = index.file_metadata(p).unwrap();
        assert_eq!(e.file_size, ALPHA.len() as u64);
        assert!(!e.is_empty);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Rescan diffing
// ─────────────────────────────────────────────────────────────────────────────

fn indexed(paths: &[&Path]) -> DirectoryIndex {
    let mut index = DirectoryIndex::new();
    for p in paths {
        assert!(index.add_file(p));
    }
    index
}

#[test]
fn diff_skips_when_not_ready() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let b = write_log(logs.path(), B, "");
    let index = indexed(&[&a]);
    let (new, gone) = index.diff_listing(&[b], false);
    assert!(new.is_empty() && gone.is_empty());
}

#[test]
fn diff_finds_new_and_gone() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let b = write_log(logs.path(), B, "");
    let index = indexed(&[&a]);
    let (new, gone) = index.diff_listing(std::slice::from_ref(&b), true);
    assert_eq!(new, vec![b]);
    assert_eq!(gone, vec![a]);
}

#[test]
fn diff_unchanged_listing_is_empty() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let index = indexed(&[&a]);
    let (new, gone) = index.diff_listing(&[a], true);
    assert!(new.is_empty() && gone.is_empty());
}

#[test]
fn diff_ignores_empty_listing_with_nonempty_index() {
    // A folder that lists empty while logs are indexed is a mount or sync
    // hiccup, never "every log was deleted"
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let index = indexed(&[&a]);
    let (new, gone) = index.diff_listing(&[], true);
    assert!(new.is_empty() && gone.is_empty());
}

#[test]
fn diff_ignores_non_combat_names() {
    let logs = tempfile::tempdir().unwrap();
    let a = write_log(logs.path(), A, "");
    let index = indexed(&[&a]);
    let listing = [a, logs.path().join("notes.txt"), logs.path().join(format!("{B}.zst"))];
    let (new, gone) = index.diff_listing(&listing, true);
    assert!(new.is_empty() && gone.is_empty());
}
