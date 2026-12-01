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

#[test]
fn extract_areas_finds_area_entered_lines() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("combat_2026-11-01_10_00_00_000001.txt");
    let enter = "[18:28:08.183] [@Jerran Zeva#689501114780828|(-8.56,3.11,-0.98,358.89)|(426912/442951)] [] [] [AreaEntered {836045448953664}: The Dread Palace {137438993410} 8 Player Master {836045448953655}] (he3000) <v7.0.0b>\r\n";
    let other = "[18:28:09.000] [@Jerran Zeva#689501114780828|(0,0,0,0)|(1/1)] [] [] [Event {836045448945472}: AbilityActivate {836045448945479}]\r\n";
    fs::write(&p, format!("{other}{enter}{other}{enter}")).unwrap();
    let known: HashSet<i64> = [137438993410].into_iter().collect();
    let areas = extract_areas_from_file(&p, &known).unwrap();
    assert_eq!(areas.len(), 1, "same area + difficulty is listed once");
    assert_eq!(areas[0].area_id, 137438993410);
    assert_eq!(areas[0].difficulty_name, "8 Player Master");
    let none = extract_areas_from_file(&p, &HashSet::new()).unwrap();
    assert!(none.is_empty(), "areas without definitions are not indexed");
}
