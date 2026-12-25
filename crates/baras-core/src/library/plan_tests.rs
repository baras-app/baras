use std::fs;

use baras_engine::log::LogIndex;

use super::*;

const AREA: i64 = 137438993410;
const LOG: &str = "combat_2026-11-01_10_00_00_000001.txt";
const RENAMED: &str = "combat_2026-11-01_10_00_00_000001 first kill.txt";
const PALACE: &str = "[10:00:01.183] [@Jerran Zeva#689501114780828|(-8.56,3.11,-0.98,358.89)|(426912/442951)] [] [] [AreaEntered {836045448953664}: The Dread Palace {137438993410} 8 Player Master {836045448953655}] (he3000) <v7.0.0b>\r\n";

fn deleted(logs: &KnownLogs, catalog: &AreaCatalog, retain: ContentTag) -> Vec<String> {
    let meta = LibraryMeta {
        retain: vec![retain],
        ..Default::default()
    };
    let view = LibraryView {
        logs,
        archived: &[],
        pulls: &PullIndex::default(),
        meta: &meta,
        catalog,
        live: None,
    };
    let rules = LogCleanup {
        delete_after_days: Some(7),
        ..Default::default()
    };
    let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let plan = plan(&view, &rules, today);
    plan.delete.into_iter().map(|log| log.filename).collect()
}

#[test]
fn cleanup_takes_only_logs_it_knows_and_never_a_renamed_one() {
    let folder = tempfile::tempdir().unwrap();
    for name in [LOG, RENAMED] {
        fs::write(folder.path().join(name), PALACE).unwrap();
    }
    let definitions = tempfile::tempdir().unwrap();
    let area = format!("[area]\nname = \"The Dread Palace\"\narea_id = {AREA}\narea_type = \"operation\"\n");
    fs::write(definitions.path().join("palace.toml"), area).unwrap();
    let catalog = AreaCatalog::load(Some(definitions.path()), None);
    let mut logs = KnownLogs {
        folder: LogIndex::list(folder.path(), LogIndex::default()).unwrap(),
        ..Default::default()
    };
    let none: [&str; 0] = [];
    assert_eq!(deleted(&logs, &catalog, ContentTag::Pvp), none, "not read yet");

    assert!(logs.folder.read_unread().is_empty());
    assert_eq!(deleted(&logs, &catalog, ContentTag::Pvp), [LOG]);
    assert_eq!(deleted(&logs, &catalog, ContentTag::MasterOps), none, "retained");
    assert_eq!(
        deleted(&logs, &AreaCatalog::default(), ContentTag::Pvp),
        none,
        "no definitions"
    );

    fs::write(folder.path().join(LOG), PALACE.repeat(2)).unwrap();
    logs.folder.look_at_all();
    assert_eq!(
        deleted(&logs, &catalog, ContentTag::Pvp),
        none,
        "grown since it was read"
    );
}
