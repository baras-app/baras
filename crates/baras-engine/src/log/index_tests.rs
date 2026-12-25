use std::fs;

use super::*;
use crate::log::LogDate;

const A: &str = "combat_2026-11-01_10_00_00_000001.txt";
const B: &str = "combat_2026-11-01_11_00_00_000001.txt";

const OTHER: &str = "[23:59:58.000] [@Bravo#1001|(5.00,6.00,7.00,8.00)|(485275/485275)] [] [] [DisciplineChanged {836045448953665}: Shadow {16141082698337403481}/Kinetic Combat {2031339142381622}]\r\n";
const FLEET: &str = "[23:59:59.139] [@Jerran Zeva#689501114780828|(4618.41,4698.29,706.02,-78.94)|(1/426912)] [] [] [AreaEntered {836045448953664}: Imperial Fleet {137438989504}] (he3000) <v7.0.0b>\r\n";
const PALACE: &str = "[00:28:08.183] [@Jerran Zeva#689501114780828|(-8.56,3.11,-0.98,358.89)|(426912/442951)] [] [] [GebietBetreten {836045448953664}: Tal der Maschineng\u{f6}tter {137438993410} 8 Spieler, Meister {836045448953655}] (he3000) <v7.0.0b>\r\n";
const COMBAT: &str = "[00:28:09.000] [@Jerran Zeva#689501114780828|(0.00,0.00,0.00,0.00)|(1/1)] [] [] [Event {836045448945472}: EnterCombat {836045448945489}]\r\n";

fn bytes(lines: &[&str]) -> Vec<u8> {
    encoding_rs::WINDOWS_1252.encode(&lines.concat()).0.into_owned()
}

fn list(folder: &Path) -> LogIndex {
    LogIndex::list(folder, LogIndex::default()).unwrap()
}

#[test]
fn only_names_as_the_game_writes_them_are_listed() {
    let folder = tempfile::tempdir().unwrap();
    for name in [
        B,
        A,
        "combat_2026-11-01_10_00_00_000001 (1).txt",
        "combat_2026-11-01_10_00_00_000001 first kill.txt",
        "raid combat_2026-11-01_10_00_00_000001.txt",
        "combat_2026-11-01_10_00_00_000001",
        "combat_2026-11-01_10_00_00_000001.txt.zst",
        "combat_raid night.txt",
        "notes.txt",
    ] {
        fs::write(folder.path().join(name), COMBAT).unwrap();
    }
    fs::create_dir(folder.path().join("combat_2026-11-01_12_00_00_000001.txt")).unwrap();

    let mut index = list(folder.path());
    let names: Vec<_> = index.logs().iter().map(LogEntry::file_name).collect();
    assert_eq!(names, [A, B]);
    let newest = LogIndex::newest_in(folder.path()).unwrap();
    assert_eq!(newest.newest().map(LogEntry::file_name), Some(B));
    assert!(!index.add(&folder.path().join("combat_2026-11-01_10_00_00_000001 (1).txt")));
    assert_eq!(index.logs().len(), 2);
}

#[test]
fn a_log_read_while_it_grows_says_the_same_as_one_read_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("combat_2026-11-01_23_59_58_000001.txt");
    let log = bytes(&[OTHER, FLEET, PALACE, COMBAT, PALACE]);
    fs::write(&path, &log).unwrap();
    let whole = LogContents::of(&path, None).unwrap();

    let player = whole.player.as_ref().unwrap();
    assert_eq!((player.id, player.name.as_str()), (689501114780828, "Jerran Zeva"));
    assert_eq!(whole.server.as_deref(), Some("he3000"));
    assert_eq!(whole.last_event_at.unwrap().to_string(), "2026-11-02 00:28:08.183");
    let areas: Vec<_> = whole
        .areas
        .iter()
        .map(|area| (area.area_id, area.area_name.as_str(), area.difficulty_id))
        .collect();
    assert_eq!(
        areas,
        [
            (137438989504, "Imperial Fleet", 0),
            (137438993410, "Tal der Maschineng\u{f6}tter", 836045448953655)
        ]
    );

    for cut in 0..log.len() {
        fs::write(&path, &log[..cut]).unwrap();
        let mut entry = LogEntry::at(&path).unwrap();
        if entry.needs_reading() {
            entry.read().unwrap();
        }
        fs::write(&path, &log).unwrap();
        entry.look();
        assert!(entry.current_contents().is_none(), "cut at {cut}");
        entry.read().unwrap();
        assert_eq!(entry.contents.as_ref(), Some(&whole), "cut at {cut}");
    }
}

#[test]
fn a_log_replaced_by_another_is_read_anew() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(A);
    fs::write(&path, bytes(&[FLEET])).unwrap();
    let mut index = list(folder.path());
    assert!(index.read_unread().is_empty());
    fs::write(&path, bytes(&[PALACE, COMBAT, COMBAT])).unwrap();

    let mut index = LogIndex::list(folder.path(), index).unwrap();
    assert_eq!(index.unread().count(), 1);
    index.read_unread();
    let contents = index.logs()[0].current_contents().unwrap();
    assert_eq!(contents.areas.len(), 1);
    assert_eq!(contents.areas[0].area_id, 137438993410);
}

#[test]
fn a_known_log_is_not_read_again() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(A);
    fs::write(&path, bytes(&[FLEET])).unwrap();
    let mut index = list(folder.path());
    index.read_unread();
    let saved = serde_json::to_string(&index).unwrap();

    let known = serde_json::from_str(&saved).unwrap();
    let index = LogIndex::list(folder.path(), known).unwrap();
    assert_eq!(index.unread().count(), 0);
    assert!(index.newest().unwrap().current_contents().is_some());
}

#[test]
fn a_log_with_only_fights_names_its_player() {
    let date = LogDate::from_name(A).unwrap();
    let contents = LogContents::from_reader(io::Cursor::new(bytes(&[OTHER, COMBAT])), date).unwrap();
    assert_eq!(contents.player.unwrap().name, "Jerran Zeva");
}
