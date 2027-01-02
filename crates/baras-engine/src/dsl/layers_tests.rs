use std::path::Path;

use super::*;

const OURS: &str = r#"
[area]
name = "Op"
area_id = 7

[[boss]]
id = "rev"
name = "Rev"
is_final_boss = true

[[boss.entities]]
name = "Rev"
ids = [1]
is_boss = true
is_kill_target = true

[[boss.phase]]
id = "p1"
name = "P1"
trigger = { type = "combat_start" }

[[boss.timer]]
id = "leap"
name = "Leap"
trigger = { type = "ability_cast", abilities = [5] }
duration_secs = 20.0
cancel_trigger = { type = "combat_end" }
color = [1, 2, 3, 255]
"#;

fn with(own: &str) -> Layers {
    let mut layers = Layers::default();
    layers.add_text(Path::new("op.toml"), OURS).unwrap();
    layers.add_text(Path::new("mine.toml"), own).unwrap();
    layers
}

fn problems(layers: &Layers) -> Vec<(Option<usize>, &str)> {
    layers.problems.iter().map(|p| (p.line, p.message.as_str())).collect()
}

#[test]
fn an_entry_changes_only_the_fields_it_names() {
    let ours = with("").bosses.remove(0);
    let layers = with(
        r#"[[boss]]
id = "rev"
is_final_boss = false

[[boss.timer]]
id = "leap"
duration_secs = 14.0
reset = ["cancel_trigger"]

[[boss.phases]]
id = "p1"
trigger = { type = "combat_end" }

[[boss.entities]]
name = "Rev"
ids = [1, 2]

[[boss.timer]]
id = "mine"
name = "Mine"
trigger = { type = "combat_start" }
duration_secs = 5.0
"#,
    );
    assert!(layers.problems.is_empty(), "{:?}", layers.problems);
    let boss = &layers.bosses[0];
    let mut expected = ours.clone();
    expected.is_final_boss = false;
    expected.timers[0].duration_secs = 14.0;
    expected.timers[0].cancel_trigger = None;
    expected.phases[0].start_trigger = crate::dsl::Trigger::CombatEnd;
    expected.entities[0].ids = vec![1, 2];
    expected.timers.push(boss.timers[1].clone());
    assert_eq!(*boss, expected);
    assert_eq!(boss.timers[1].id, "mine");
}

#[test]
fn a_mistake_costs_only_its_entry() {
    let layers = with(
        r#"[[boss]]
id = "rev"
enabled = "no"
notes = "stack"

[[boss.timer]]
id = "leap"
name = "Jump"
duration_secs = "fast"

[[boss.timer]]
id = "leaps"
duration_secs = 14.0

[[boss.timer]]
id = "slow"
name = "Slow"
trigger = { type = "combat_start" }
duration_secs = -5.0

[[boss.timer]]
id = "mine"
name = "Mine"
trigger = { type = "combat_start" }
duration_secs = 5.0

[[boss]]
id = "revv"

[[boss.timer]]
id = "lost"
"#,
    );
    let found = problems(&layers);
    let lines: Vec<_> = found.iter().map(|(line, _)| line.unwrap()).collect();
    assert_eq!(lines, [3, 9, 11, 19, 28], "{found:?}");
    assert!(
        found[1].1.starts_with("this change is skipped, duration_secs: "),
        "{found:?}"
    );
    assert!(found[2].1.contains("`leap`"), "{found:?}");
    assert!(found[4].1.contains("`rev`"), "{found:?}");
    let boss = &layers.bosses[0];
    assert_eq!(
        (layers.bosses.len(), boss.enabled, boss.notes.as_deref()),
        (1, true, Some("stack"))
    );
    let timers: Vec<_> = boss.timers.iter().map(|t| (t.id.as_str(), t.duration_secs)).collect();
    assert_eq!(timers, [("leap", 20.0), ("mine", 5.0)]);
    assert_eq!(boss.timers[0].name, "Leap");
}

/// The app starts from these typed, and an overlay turns them into tables and back
#[test]
fn every_shipped_item_survives_being_laid_on_itself() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");
    let files = crate::dsl::loader::definition_files(&root).unwrap();
    assert!(!files.is_empty());
    for path in files {
        let alone = crate::dsl::load_bosses_from_file(&path).unwrap();
        let once = Layers::read([&path]);
        assert!(once.problems.is_empty(), "{:?}", once.problems);
        assert!(once.bosses == alone, "{}", path.display());
        let twice = Layers::read([&path, &path]);
        assert!(twice.problems.is_empty(), "{:?}", twice.problems);
        assert!(twice.bosses == alone, "{} on itself", path.display());
    }
}
