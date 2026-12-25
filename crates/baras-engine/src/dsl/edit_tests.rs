use std::fs;

use super::*;
use crate::dsl::build_area_index;

const OURS: &str = r#"
[area]
name = "Op"
area_id = 7

[[boss]]
id = "rev"
name = "Rev"

[[boss.entities]]
name = "Rev"
ids = [1]
is_boss = true
is_kill_target = true

[[boss.timer]]
id = "leap"
name = "Leap"
trigger = { type = "combat_start" }
duration_secs = 20.0
color = [255, 0, 0, 255]
"#;

struct Folders {
    root: tempfile::TempDir,
}

impl Folders {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("ours")).unwrap();
        fs::create_dir_all(root.path().join("mine")).unwrap();
        fs::write(root.path().join("ours/op.toml"), OURS).unwrap();
        Self { root }
    }

    fn own(&self, name: &str) -> PathBuf {
        self.root.path().join("mine").join(name)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.own(name)).unwrap()
    }

    fn area(&self) -> AreaIndexEntry {
        let index = build_area_index(&self.root.path().join("ours"), Some(&self.root.path().join("mine"))).unwrap();
        index[&7].clone()
    }

    fn edit<T>(&self, change: impl FnOnce(AreaEditor) -> T) -> T {
        change(AreaEditor::new(&self.area(), &self.root.path().join("mine")))
    }

    fn boss(&self) -> BossEncounterDefinition {
        let layers = Layers::read(self.area().all_files());
        assert!(layers.problems.is_empty(), "{:?}", layers.problems);
        layers.bosses.into_iter().next().unwrap()
    }

    fn save_timer(&self, change: impl FnOnce(&mut crate::dsl::BossTimerDefinition)) -> Result<(), EditError> {
        let mut timer = self.boss().timers.remove(0);
        change(&mut timer);
        self.edit(|area| area.set_item("rev", &EncounterItem::Timer(timer), None))
    }
}

#[test]
fn an_edit_holds_what_changed_and_undoing_it_removes_the_file() {
    let folders = Folders::new();
    folders
        .save_timer(|t| {
            t.duration_secs = 14.0;
            t.color = [0, 0, 255, 255];
        })
        .unwrap();
    let written: toml::Table = toml::from_str(&folders.text("op_custom.toml")).unwrap();
    assert_eq!(written["area"]["area_id"].as_integer(), Some(7));
    let timer = written["boss"][0]["timer"][0].as_table().unwrap();
    assert_eq!(
        timer.keys().collect::<Vec<_>>(),
        ["id", "duration_secs"],
        "the color is a preference"
    );
    assert_eq!(folders.boss().timers[0].duration_secs, 14.0);

    folders.save_timer(|t| t.duration_secs = 20.0).unwrap();
    assert!(!folders.own("op_custom.toml").exists());
}

#[test]
fn an_old_full_copy_shrinks_to_its_changes_on_the_next_save() {
    let folders = Folders::new();
    let copy = r#"[[boss]]
id = "rev"

[[boss.timer]]
id = "leap"
name = "Leap"
trigger = { type = "combat_start" }
duration_secs = 14.0
color = [255, 0, 0, 255]

[[boss.entities]]
name = "Rev"
ids = [1, 2]
is_boss = true
"#;
    fs::write(folders.own("op_custom.toml"), copy).unwrap();
    let boss = folders.boss();
    assert!(boss.entities[0].is_kill_target(), "ours, as the copy does not name it");
    folders.save_timer(|t| t.duration_secs = 15.0).unwrap();
    let written: toml::Table = toml::from_str(&folders.text("op_custom.toml")).unwrap();
    assert_eq!(written["boss"][0]["timer"][0].as_table().unwrap().len(), 2);
    assert_eq!(folders.boss().entities, boss.entities, "what was not edited stays");
}

#[test]
fn saving_keeps_entries_that_cannot_be_used() {
    let folders = Folders::new();
    let own = r#"[[boss]]
id = "rev"

[[boss.timer]]
id = "broken"
name = "Broken"
duration_secs = "fast"
from_the_future = true
"#;
    fs::write(
        folders.own("whatever_custom.toml"),
        format!("[area]\nname = \"Op\"\narea_id = 7\n{own}"),
    )
    .unwrap();
    let mut timer = Layers::read(folders.area().all_files()).bosses[0].timers[0].clone();
    timer.duration_secs = 14.0;
    folders
        .edit(|area| area.set_item("rev", &EncounterItem::Timer(timer), None))
        .unwrap();
    let written = folders.text("whatever_custom.toml");
    assert!(
        written.contains("duration_secs = \"fast\"") && written.contains("from_the_future = true"),
        "{written}"
    );
    assert!(written.contains("duration_secs = 14.0"), "{written}");
}

#[test]
fn a_file_that_cannot_be_read_is_never_written() {
    let folders = Folders::new();
    for broken in [
        "[area]\nname = \"Op\"\narea_id = 7\n[[boss]]\nid = \"rev\"\nname = ".to_string(),
        format!(
            "version = {}\n\n[boss]\nrev = {{ name = \"Rev\" }}\n",
            crate::dsl::ENCOUNTER_DSL_VERSION + 1
        ),
    ] {
        let path = folders.own("op_custom.toml");
        fs::write(&path, &broken).unwrap();
        let mut area = folders.area();
        area.edits = vec![path.clone()];
        let mut timer = Layers::read(&area.files).bosses[0].timers[0].clone();
        timer.duration_secs = 14.0;
        let dir = folders.root.path().join("mine");
        let editor = AreaEditor::new(&area, &dir);
        assert!(
            editor
                .set_item("rev", &EncounterItem::Timer(timer.clone()), None)
                .is_err()
        );
        assert!(editor.remove_item("rev", EncounterItemKind::Timer, "leap").is_err());
        area.edits.clear();
        let editor = AreaEditor::new(&area, &dir);
        assert!(editor.set_item("rev", &EncounterItem::Timer(timer), None).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}

#[test]
fn an_edit_goes_to_the_file_that_counts() {
    let folders = Folders::new();
    let area = |secs: &str| {
        format!(
            "[area]\nname = \"Op\"\narea_id = 7\n[[boss]]\nid = \"rev\"\n[[boss.timer]]\nid = \"leap\"\nduration_secs = {secs}\n"
        )
    };
    fs::write(folders.own("a_guild.toml"), area("10.0")).unwrap();
    fs::write(folders.own("b_guild.toml"), area("11.0")).unwrap();
    folders.save_timer(|t| t.duration_secs = 14.0).unwrap();
    assert_eq!(folders.boss().timers[0].duration_secs, 14.0);
    assert!(folders.text("a_guild.toml").contains("10.0") && folders.text("b_guild.toml").contains("14.0"));

    assert!(
        folders
            .edit(|area| area.remove_item("rev", EncounterItemKind::Timer, "leap"))
            .unwrap()
    );
    assert_eq!(folders.boss().timers[0].duration_secs, 20.0, "ours again");
}

#[test]
fn the_fields_and_bosses_of_an_area_can_be_changed_and_taken_back() {
    let folders = Folders::new();
    folders
        .edit(|area| {
            area.change_boss("rev", |b| {
                b.notes = Some("stack left".into());
                b.enabled = false;
            })
        })
        .unwrap();
    assert_eq!(
        (folders.boss().notes.as_deref(), folders.boss().enabled),
        (Some("stack left"), false)
    );
    folders
        .edit(|area| {
            area.change_boss("rev", |b| {
                b.notes = None;
                b.enabled = true;
            })
        })
        .unwrap();
    assert!(!folders.own("op_custom.toml").exists());

    let new = BossEncounterDefinition {
        id: "add".into(),
        name: "Add".into(),
        ..Default::default()
    };
    folders.edit(|area| area.add_boss(&new)).unwrap();
    assert!(matches!(
        folders.edit(|area| area.add_boss(&new)),
        Err(EditError::BossExists(_))
    ));
    assert_eq!(Layers::read(folders.area().all_files()).bosses[1].name, "Add");
    folders.edit(|area| area.remove_boss("add")).unwrap();
    assert!(matches!(
        folders.edit(|area| area.remove_boss("rev")),
        Err(EditError::BuiltInBoss)
    ));
}

#[test]
fn a_renamed_entity_of_the_players_own_keeps_its_place() {
    let folders = Folders::new();
    let own = "[area]\nname = \"Mine\"\narea_id = 8\n[[boss]]\nid = \"b\"\nname = \"B\"\n[[boss.entities]]\nname = \"One\"\nids = [1]\n[[boss.entities]]\nname = \"Two\"\nids = [2]\n";
    fs::write(folders.own("my_area.toml"), own).unwrap();
    let dir = folders.root.path().join("mine");
    let index = build_area_index(&folders.root.path().join("ours"), Some(&dir)).unwrap();
    let editor = AreaEditor::new(&index[&8], &dir);
    let mut entity = Layers::read(index[&8].all_files()).bosses[0].entities[0].clone();
    entity.name = "Uno".into();
    editor
        .set_item("b", &EncounterItem::Entity(entity), Some("One"))
        .unwrap();
    let names: Vec<String> = Layers::read(index[&8].all_files()).bosses[0]
        .entities
        .iter()
        .map(|e| e.name.clone())
        .collect();
    assert_eq!(names, ["Uno", "Two"]);
}

const AREA: &str = "[area]\nname = \"Op\"\narea_id = 7\n";

fn timer(id: &str) -> crate::dsl::BossTimerDefinition {
    toml::from_str(&format!(
        "id = \"{id}\"\nname = \"T\"\ntrigger = {{ type = \"combat_start\" }}\nduration_secs = 5.0"
    ))
    .unwrap()
}

#[test]
fn new_items_and_imports_count_over_every_other_file() {
    let folders = Folders::new();
    let guild = r#"[[boss]]
id = "add"
name = "Add"
[[boss]]
id = "rev"
[[boss.timer]]
id = "leap"
duration_secs = 10.0
"#;
    // Sorts after `op_custom.toml`
    fs::write(folders.own("zz_guild.toml"), format!("{AREA}{guild}")).unwrap();
    let mine = EncounterItem::Timer(timer("mine"));
    folders.edit(|area| area.set_item("add", &mine, None)).unwrap();
    let mut import = folders.boss();
    import.timers[0].duration_secs = 14.0;
    folders.edit(|area| area.add(&[import])).unwrap();
    let layers = Layers::read(folders.area().all_files());
    assert!(layers.problems.is_empty(), "{:?}", layers.problems);
    assert_eq!(layers.bosses[0].timers[0].duration_secs, 14.0);
    assert!(layers.bosses[1].contains_item(&mine));

    // Going back to ours counts over the guild's too
    let ours = Layers::read(&folders.area().files).bosses;
    folders.edit(|area| area.add(&ours)).unwrap();
    assert_eq!(folders.boss().timers[0].duration_secs, 20.0);
}

#[test]
fn a_shared_file_makes_the_same_timers_elsewhere() {
    let folders = Folders::new();
    fs::write(folders.root.path().join("ours/op.toml"), OURS.replace("color", "cancel_trigger = { type = \"boss_hp_below\", hp_percent = 5.0 }\naudio = { enabled = true, file = \"a.mp3\" }\ncolor")).unwrap();
    let mut boss = folders.boss();
    boss.timers[0].cancel_trigger = None;
    boss.timers[0].audio.enabled = false;
    let text = folders
        .edit(|area| area.share(std::slice::from_ref(&boss)))
        .unwrap()
        .unwrap();
    assert!(!text.contains("combat_start"), "only what differs: {text}");
    let there = Layers::read(folders.area().all_files()).on_top(&text).unwrap();
    assert!(there.problems.is_empty(), "{:?}", there.problems);
    assert_eq!(there.bosses[0].timers, boss.timers);
    let ours = Layers::read(&folders.area().files).bosses;
    assert_eq!(folders.edit(|area| area.share(&ours)).unwrap(), None);
}

#[test]
fn a_list_with_single_brackets_is_kept() {
    let folders = Folders::new();
    for text in [
        format!("{AREA}[boss]\nid = \"rev\"\nnotes = \"x\"\n"),
        format!("{AREA}[[boss]]\nid = \"rev\"\n[boss.timer]\nid = \"leap\"\nduration_secs = 9.0\n"),
    ] {
        fs::write(folders.own("op_custom.toml"), &text).unwrap();
        let mut changed = timer("leap");
        changed.duration_secs = 1.0;
        let saved = folders.edit(|area| area.set_item("rev", &EncounterItem::Timer(changed), None));
        assert!(matches!(saved, Err(EditError::Brackets { .. })), "{saved:?}");
        assert_eq!(folders.text("op_custom.toml"), text);
    }
}

#[test]
fn an_entry_that_is_not_used_is_not_written_over() {
    let folders = Folders::new();
    let text = format!(
        "{AREA}[[boss]]\nid = \"rev\"\nvictory_trigger = 5\n[[boss.timer]]\nid = \"leap\"\nduration_secs = \"fast\"\n"
    );
    fs::write(folders.own("op_custom.toml"), &text).unwrap();
    let mut leap = Layers::read(folders.area().all_files()).bosses[0].timers[0].clone();
    leap.color = [9, 9, 9, 255];
    folders
        .edit(|area| area.set_item("rev", &EncounterItem::Timer(leap.clone()), None))
        .unwrap();
    assert_eq!(folders.text("op_custom.toml"), text, "a color is a preference");
    leap.duration_secs = 3.0;
    let saved = folders.edit(|area| area.set_item("rev", &EncounterItem::Timer(leap), None));
    assert!(
        matches!(saved, Err(EditError::BrokenEntry { line: 9, .. })),
        "{saved:?}"
    );
    folders
        .edit(|area| area.change_boss("rev", |b| b.enabled = false))
        .unwrap();
    let text = folders.text("op_custom.toml");
    assert!(
        text.contains("victory_trigger = 5") && text.contains("enabled = false"),
        "{text}"
    );
}

#[test]
fn a_rename_never_lands_on_another_entity() {
    let folders = Folders::new();
    let own = format!("{AREA}[[boss]]\nid = \"rev\"\n[[boss.entities]]\nname = \"Add\"\nids = [5]\n");
    fs::write(folders.own("op_custom.toml"), &own).unwrap();
    let mut entity = folders.boss().entities[1].clone();
    entity.name = "Rev".into();
    let saved = folders.edit(|area| area.set_item("rev", &EncounterItem::Entity(entity), Some("Add")));
    assert!(matches!(saved, Err(EditError::ItemExists(_))), "{saved:?}");
    assert_eq!(folders.text("op_custom.toml"), own);
}

#[test]
fn the_looks_of_a_timer_of_the_players_own_are_in_its_file() {
    let folders = Folders::new();
    let own = "[[boss]]\nid = \"rev\"\n[[boss.timer]]\nid = \"mine\"\n";
    fs::write(
        folders.own("a.toml"),
        format!("{AREA}{own}name = \"M\"\ntrigger = {{ type = \"combat_start\" }}\n"),
    )
    .unwrap();
    fs::write(folders.own("b.toml"), format!("{AREA}{own}duration_secs = 9.0\n")).unwrap();
    let mut mine = folders.boss().timers[1].clone();
    mine.color = [9, 9, 9, 255];
    mine.enabled = false;
    folders
        .edit(|area| area.set_item("rev", &EncounterItem::Timer(mine.clone()), None))
        .unwrap();
    assert_eq!(folders.boss().timers[1], mine);
}

#[test]
fn a_boss_that_is_in_a_file_twice_is_edited_where_it_counts() {
    let folders = Folders::new();
    let twice = "[[boss]]\nid = \"rev\"\nnotes = \"one\"\n[[boss]]\nid = \"rev\"\nnotes = \"two\"\n[[boss.timer]]\nid = \"leap\"\nduration_secs = 9.0\n";
    fs::write(folders.own("op_custom.toml"), format!("{AREA}{twice}")).unwrap();
    folders.save_timer(|t| t.duration_secs = 8.0).unwrap();
    assert_eq!(folders.boss().timers[0].duration_secs, 8.0);
    folders
        .edit(|area| area.change_boss("rev", |b| b.notes = Some("three".into())))
        .unwrap();
    assert_eq!(folders.boss().notes.as_deref(), Some("three"));
    assert!(
        folders
            .edit(|area| area.remove_item("rev", EncounterItemKind::Timer, "leap"))
            .unwrap()
    );
    assert_eq!(folders.boss().timers[0].duration_secs, 20.0);
}

#[test]
fn two_entities_of_one_name_stay_two() {
    let folders = Folders::new();
    let guards = "[[boss.entities]]\nname = \"Guard\"\nids = [1]\n[[boss.entities]]\nname = \"Guard\"\nids = [2]\n";
    let new = Layers::default()
        .on_top(&format!("[[boss]]\nid = \"new\"\nname = \"New\"\n{guards}"))
        .unwrap();
    folders.edit(|area| area.add(&new.bosses)).unwrap();
    let there = Layers::read(folders.area().all_files()).bosses.pop().unwrap();
    assert_eq!(there.entities, new.bosses[0].entities);
    let mut guard = there.entities[1].clone();
    guard.ids = vec![3];
    let saved = folders.edit(|area| area.set_item("new", &EncounterItem::Entity(guard), None));
    assert!(matches!(saved, Err(EditError::SameName(_))), "{saved:?}");
}

#[test]
fn timers_behind_a_mover_or_a_shield_count_as_phase_relevant() {
    let boss: BossEncounterDefinition = toml::from_str(
        r#"
id = "b"
name = "B"

[[entities]]
name = "B"
ids = [1]
[[entities.shields]]
label = "Shield"
start_trigger = { type = "timer_expires", timer_id = "shield_up" }
end_trigger = { type = "combat_end" }

[[counters]]
id = "c"
name = "C"
increment_on = { type = "timer_expires", timer_id = "moved" }

[[timer]]
id = "moved"
name = "Moved"
trigger = { type = "combat_start" }
duration_secs = 10.0

[[timer]]
id = "mover"
name = "Mover"
trigger = { type = "combat_start" }
duration_secs = 5.0
moves_timer = ["moved"]

[[timer]]
id = "shield_up"
name = "Shield"
trigger = { type = "combat_start" }
duration_secs = 5.0

[[timer]]
id = "unrelated"
name = "Unrelated"
trigger = { type = "combat_start" }
duration_secs = 5.0
"#,
    )
    .unwrap();
    let mut ids: Vec<_> = boss.phase_relevant_timer_ids().into_iter().collect();
    ids.sort();
    assert_eq!(ids, ["moved", "mover", "shield_up"]);
}
