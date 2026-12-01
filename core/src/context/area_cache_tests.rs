use super::*;

fn entry() -> FileAreaIndex {
    FileAreaIndex {
        modified_secs: 1,
        areas: Vec::new(),
        scanned_with: SCAN_VERSION,
    }
}

#[test]
fn rekey_moves_entries() {
    let mut cache = LogAreaCache::new();
    let (a, b, c) = (
        PathBuf::from("/old/a.zst"),
        PathBuf::from("/new/a.zst"),
        PathBuf::from("/old/c.zst"),
    );
    cache.insert(a.clone(), entry());
    cache.insert(c.clone(), entry());
    cache.rekey(&[(a.clone(), b.clone())]);
    assert!(cache.get(&a).is_none());
    assert!(cache.get(&b).is_some());
    assert!(cache.get(&c).is_some());
}

#[test]
fn prune_drops_missing_without_guard() {
    let dir = tempfile::tempdir().unwrap();
    let present = dir.path().join("here.txt");
    fs::write(&present, b"x").unwrap();
    let mut cache = LogAreaCache::new();
    cache.insert(present.clone(), entry());
    cache.insert(dir.path().join("gone.txt"), entry());
    cache.prune_missing(None);
    assert_eq!(cache.len(), 1);
    assert!(cache.get(&present).is_some());
}

#[test]
fn prune_keeps_entries_under_unreachable_archive() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("unplugged-drive/archive");
    let mut cache = LogAreaCache::new();
    cache.insert(archive.join("a.txt.zst"), entry());
    cache.insert(dir.path().join("gone.txt"), entry());
    cache.prune_missing(Some(&archive));
    assert_eq!(cache.len(), 1);
    assert!(cache.get(&archive.join("a.txt.zst")).is_some());
}
