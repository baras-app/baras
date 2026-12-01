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
