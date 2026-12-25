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
