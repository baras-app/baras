use super::*;
use notify::event::{CreateKind, DataChange, MetadataKind, ModifyKind, RemoveKind, RenameMode};

const LOG: &str = "/logs/combat_2026-11-01_10_00_00_000001.txt";
const LOG2: &str = "/logs/combat_2026-11-01_11_00_00_000001.txt";

fn ev(kind: EventKind, paths: &[&str]) -> Event {
    paths.iter().fold(Event::new(kind), |e, p| e.add_path(PathBuf::from(p)))
}

// ─────────────────────────────────────────────────────────────────────────────
// Characterization: today's mapping
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn create_combat_log_is_new_file() {
    assert_eq!(
        classify_event(ev(EventKind::Create(CreateKind::File), &[LOG])),
        Some(DirectoryEvent::NewFile(LOG.into()))
    );
}

#[test]
fn create_other_file_is_ignored() {
    assert_eq!(
        classify_event(ev(EventKind::Create(CreateKind::File), &["/logs/notes.txt"])),
        None
    );
}

#[test]
fn remove_combat_log_is_removed() {
    assert_eq!(
        classify_event(ev(EventKind::Remove(RemoveKind::File), &[LOG])),
        Some(DirectoryEvent::FileRemoved(LOG.into()))
    );
}

#[test]
fn modify_data_is_modified() {
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Data(DataChange::Any)), &[LOG])),
        Some(DirectoryEvent::FileModified(LOG.into()))
    );
}

#[test]
fn modify_any_is_modified() {
    // Windows reports most writes this way
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Any), &[LOG])),
        Some(DirectoryEvent::FileModified(LOG.into()))
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Metadata noise and renames
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn modify_metadata_is_ignored() {
    // Sync clients flip attributes on every file they touch
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)), &[LOG])),
        None
    );
}

#[test]
fn rename_from_is_removed() {
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Name(RenameMode::From)), &[LOG])),
        Some(DirectoryEvent::FileRemoved(LOG.into()))
    );
}

#[test]
fn rename_to_is_new_file() {
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Name(RenameMode::To)), &[LOG])),
        Some(DirectoryEvent::NewFile(LOG.into()))
    );
}

#[test]
fn rename_both_is_new_file_for_target() {
    assert_eq!(
        classify_event(ev(EventKind::Modify(ModifyKind::Name(RenameMode::Both)), &[LOG, LOG2])),
        Some(DirectoryEvent::NewFile(LOG2.into()))
    );
}

#[test]
fn rename_both_into_log_from_temp_name_is_new_file() {
    // Sync clients write a temp file, then rename it over the real name
    assert_eq!(
        classify_event(ev(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &["/logs/.~tmp123", LOG]
        )),
        Some(DirectoryEvent::NewFile(LOG.into()))
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Path form
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn event_paths_use_the_watched_folder_form() {
    // FSEvents reports the real path behind a symlinked log folder; the index
    // and rescan use the configured form, so events must too
    let dir = Path::new("/link/CombatLogs");
    let event = ev(
        EventKind::Create(CreateKind::File),
        &["/real/CombatLogs/combat_2026-11-01_10_00_00_000001.txt"],
    );
    assert_eq!(
        classify_event_in(event, dir),
        Some(DirectoryEvent::NewFile(
            dir.join("combat_2026-11-01_10_00_00_000001.txt")
        ))
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Rescan diffing
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn a_listing_is_compared_with_the_index() {
    let folder = tempfile::tempdir().unwrap();
    let [a, b] = [LOG, LOG2].map(|log| folder.path().join(Path::new(log).file_name().unwrap()));
    std::fs::write(&a, "").unwrap();
    std::fs::write(&b, "").unwrap();
    let mut index = LogIndex::default();
    assert!(index.add(&a));
    let none = (Vec::new(), Vec::new());

    let listing = std::slice::from_ref(&b);
    assert_eq!(diff_listing(&index, listing, true), (vec![b.clone()], vec![a.clone()]));
    assert_eq!(diff_listing(&index, listing, false), none);
    assert_eq!(diff_listing(&index, std::slice::from_ref(&a), true), none);
    // A folder that lists empty while logs are indexed is a mount or sync hiccup, never "every log was deleted"
    assert_eq!(diff_listing(&index, &[], true), none);
    let others = [a, folder.path().join("notes.txt"), b.with_extension("txt.zst")];
    assert_eq!(diff_listing(&index, &others, true), none);
}
