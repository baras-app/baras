use std::path::Path;

use super::*;

fn write(folder: &Path, name: &str, content: &str) {
    let path = folder.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// (file name, code)
fn codes(problems: &[Problem]) -> Vec<(String, &'static str)> {
    let mut codes: Vec<_> = problems
        .iter()
        .map(|p| (p.file.file_name().unwrap().to_string_lossy().into_owned(), p.code))
        .collect();
    codes.sort();
    codes
}

const TIMER: &str = r#"
[[boss]]
id = "rev"

[[boss.timer]]
id = "mine"
name = "Mine"
trigger = { type = "combat_start" }
duration_secs = "#;

#[test]
fn encounter_files_that_are_not_used_are_named() {
    let (bundled, user) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for (id, name) in [(7, "one"), (8, "two"), (9, "three")] {
        let area = format!("[area]\nname = \"{name}\"\narea_id = {id}\n{TIMER}30.0\n");
        write(bundled.path(), &format!("operations/{name}.toml"), &area);
    }
    write(user.path(), "operations/one_custom.toml", &format!("{TIMER}10.0\n"));
    write(user.path(), "one_custom.toml", &format!("{TIMER}20.0\n"));
    write(user.path(), "two_custom.toml", &format!("{TIMER}-5.0\n"));
    write(user.path(), "tree_custom.toml", &format!("{TIMER}10.0\n"));
    write(user.path(), "one.legacy_custom.toml", &format!("{TIMER}10.0\n"));
    write(user.path(), "broken.toml", "[area\n");
    write(user.path(), "homeless.toml", &format!("{TIMER}10.0\n"));

    let encounters = Encounters::from_folder(bundled.path()).unwrap();
    assert!(encounters.problems().is_empty());
    let encounters = encounters.and_folder(user.path()).unwrap();
    let expected = [
        ("broken.toml", "unreadable"),
        ("homeless.toml", "no-area"),
        ("tree_custom.toml", "no-area"),
        ("two_custom.toml", "bad-number"),
    ];
    assert_eq!(
        codes(encounters.problems()),
        expected.map(|(name, code)| (name.to_string(), code))
    );
    let load = encounters.files.into_loader();
    let duration = |area| load(area).unwrap().bosses[0].timers[0].duration_secs;
    assert_eq!((duration(7), duration(8)), (10.0, 30.0));
}

#[test]
fn the_hash_changes_with_every_file_that_makes_rules() {
    let hash = |files: &[(&str, &str)], own: Option<&str>| {
        let (bundled, user) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for (name, content) in files {
            write(bundled.path(), name, content);
        }
        let encounters = Encounters::from_folder(bundled.path()).unwrap();
        let encounters = match own {
            Some(content) => {
                write(user.path(), "one_custom.toml", content);
                encounters.and_folder(user.path()).unwrap()
            }
            None => encounters,
        };
        encounters.hash().unwrap()
    };
    let rules = [
        ("operations/one.toml", "version = 1"),
        ("operations/one.model.json", "{}"),
    ];
    let same = hash(&rules, None);
    assert_eq!(same.len(), 64);
    assert_eq!(hash(&[rules[1], rules[0], ("notes.md", "not a rule")], None), same);
    assert_ne!(hash(&[rules[0], ("operations/one.model.json", "{ }")], None), same);
    assert_ne!(hash(&[("other/one.toml", "version = 1"), rules[1]], None), same);
    assert_ne!(hash(&rules, Some("version = 1")), same);
    assert_eq!(Encounters::from_loader(|_| None).hash(), None);
}

#[test]
fn files_for_one_area_lie_on_top_of_each_other_whatever_their_names() {
    let (bundled, user) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let area = |rest: &str| format!("[area]\nname = \"Op\"\narea_id = 7\n{rest}");
    write(bundled.path(), "op.toml", &area(&format!("{TIMER}30.0\n")));
    let change = |field: &str| {
        area(&format!(
            "[[boss]]\nid = \"rev\"\n[[boss.timer]]\nid = \"mine\"\n{field}\n"
        ))
    };
    write(user.path(), "b.toml", &change("duration_secs = 20.0"));
    write(
        user.path(),
        "sub/a.toml",
        &change("name = \"Theirs\"\nduration_secs = 10.0"),
    );
    write(
        user.path(),
        "op_custom.toml",
        &format!("{TIMER}15.0\n").replace("Mine", "Old Edit"),
    );
    let encounters = Encounters::from_folder(bundled.path())
        .unwrap()
        .and_folder(user.path())
        .unwrap();
    assert!(encounters.problems().is_empty(), "{:?}", encounters.problems());
    let bosses = encounters.files.into_loader()(7).unwrap().bosses;
    let timer = &bosses[0].timers[0];
    assert_eq!((timer.name.as_str(), timer.duration_secs), ("Old Edit", 15.0));
}

#[test]
fn an_effects_file_changes_only_the_fields_it_names() {
    let full = |id: &str| {
        format!(
            "[[effect]]\nid = \"{id}\"\nname = \"Probe\"\nduration_secs = 20.0\n\
             trigger = {{ type = \"effect_applied\", effects = [42] }}\n"
        )
    };
    let (bundled, user) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(bundled.path(), "hots.toml", &full("probe"));
    let own = format!(
        "version = 3\n[[effect]]\nid = \"probe\"\ncolor = [1, 2, 3, 255]\n[[effect]]\nid = \"porbe\"\nenabled = false\n{}",
        full("own")
    );
    write(user.path(), "effects.toml", &own);

    let load = || {
        Effects::from_folder(bundled.path())
            .unwrap()
            .and_folder(user.path())
            .unwrap()
    };
    let effects = load();
    let probe = effects.definitions.get("probe").unwrap();
    assert_eq!((probe.color, probe.duration_secs), (Some([1, 2, 3, 255]), Some(20.0)));
    assert!(effects.definitions.get("own").is_some());
    assert_eq!(effects.problems().len(), 1);
    assert_eq!(effects.problems()[0].item, "porbe");

    write(user.path(), "effects.toml", "[[effect]\n");
    let effects = load();
    assert_eq!(codes(effects.problems()), [("effects.toml".to_string(), "unreadable")]);
    assert_eq!(effects.definitions.get("probe").unwrap().color, None);
}
