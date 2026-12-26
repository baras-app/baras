use std::path::{Path, PathBuf};

use super::*;
use crate::dsl::Level;

fn codes(report: &CheckReport) -> Vec<(Option<usize>, &'static str)> {
    report.problems.iter().map(|p| (p.line, p.code)).collect()
}

#[test]
fn shipped_definitions_have_no_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
    let report = check_path(&root, Some(&root)).unwrap();
    let errors: Vec<String> = report
        .problems
        .iter()
        .filter(|p| p.level == Level::Error)
        .map(Problem::to_string)
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn a_number_no_timer_can_use_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("op.toml");
    let file = |duration: &str, elapsed: &str| {
        format!(
            r#"[area]
name = "Op"
area_id = 7

[[boss]]
id = "rev"

[[boss.timer]]
id = "t"
name = "T"
duration_secs = {duration}
trigger = {{ type = "any_of", conditions = [{{ type = "time_elapsed", secs = {elapsed} }}] }}
"#
        )
    };
    for bad in ["-5.0", "nan", "inf", "1e18"] {
        for (text, line, field) in [
            (file(bad, "0"), 11, "duration_secs"),
            (file("0", bad), 12, "trigger.conditions[0].secs"),
        ] {
            let error = crate::dsl::parse_boss_config(&text).unwrap_err().to_string();
            assert!(error.starts_with(&format!("rev timer t: {field} = ")), "{error}");
            std::fs::write(&path, text).unwrap();
            assert_eq!(codes(&check_path(&path, None).unwrap()), [(Some(line), "bad-number")]);
        }
    }
    let effect = |adjust: &str| {
        format!(
            "[[effect]]\nid = \"e\"\nname = \"E\"\ntrigger = {{ type = \"effect_applied\", effects = [1] }}\n\
             modifiers = [{{ trigger = {{ type = \"killing_blow\" }}, adjust_duration_secs = {adjust} }}]\n"
        )
    };
    assert!(crate::effects::parse_effect_definitions(&effect("-3.0")).is_ok());
    assert!(crate::effects::parse_effect_definitions(&effect("nan")).is_err());
}

#[test]
fn hit_target_needs_a_trigger_that_lands_on_someone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("effects.toml");
    for (trigger, expected) in [("damage_dealt", vec![]), ("killing_blow", vec!["never-true"])] {
        let text = format!(
            r#"[[effect]]
id = "e"
name = "E"
trigger = {{ type = "effect_applied", effects = [1] }}
modifiers = [{{ cancel = true, trigger = {{ type = "{trigger}" }}, conditions = [{{ type = "health", on = "hit_target", percent = 30.0 }}] }}]
"#
        );
        std::fs::write(&path, text).unwrap();
        let report = check_path(&path, None).unwrap();
        let found: Vec<_> = codes(&report).into_iter().map(|(_, code)| code).collect();
        assert_eq!(found, expected, "{trigger}");
    }
}

#[cfg(feature = "schema")]
#[test]
fn schemas_know_the_other_names_of_a_field() {
    let schema = encounter_schema();
    let phase = &schema["$defs"]["PhaseDefinition"];
    assert_eq!(phase["properties"]["trigger"]["deprecated"], true);
    assert_eq!(phase["additionalProperties"], false);
    assert_eq!(
        effect_schema()["$defs"]["EffectDefinition"]["additionalProperties"],
        false
    );
}

#[test]
fn an_overlay_is_checked_against_its_bundled_file() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, content: &str| -> PathBuf {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    };
    write(
        "bundled/operations/op.toml",
        r#"
[area]
name = "Op"
area_id = 7

[[boss]]
id = "rev"
name = "Rev"

[[boss.phase]]
id = "p1"
name = "P1"
start_trigger = { type = "combat_start" }
"#,
    );
    let overlay = write(
        "op_custom.toml",
        r#"[[boss]]
id = "rev"
difficulties = ["veteran"]

[[boss.timer]]
id = "mine"
name = "Mine"
duration = 30
trigger = { type = "combat_end" }
conditions = [
  { type = "phase_active", phase_ids = ["p1"] },
  { type = "phase_active", phase_ids = ["p2"] },
]
"#,
    );
    let report = check_path(&overlay, Some(&dir.path().join("bundled"))).unwrap();
    assert_eq!(
        codes(&report),
        [
            (Some(8), "unknown-field"),
            (Some(9), "never-fires"),
            (Some(12), "unknown-reference"),
        ]
    );
    assert!(
        report.notes[0].ends_with("merged into rev: +1 timer, difficulties changed"),
        "{:?}",
        report.notes
    );
}

#[test]
fn broken_references_are_found_in_every_kind_of_item() {
    let dir = tempfile::tempdir().unwrap();
    let (ours, mine) = (dir.path().join("ours"), dir.path().join("mine"));
    std::fs::create_dir_all(&ours).unwrap();
    std::fs::create_dir_all(&mine).unwrap();
    let area = "[area]\nname = \"Op\"\narea_id = 7\n";
    let boss = r#"[[boss]]
id = "rev"
name = "Rev"
[[boss.timer]]
id = "leap"
name = "Leap"
trigger = { type = "combat_start" }
duration_secs = 5.0
[[boss.phases]]
id = "p1"
name = "P1"
start_trigger = { type = "combat_start" }
"#;
    std::fs::write(ours.join("op.toml"), format!("{area}{boss}")).unwrap();
    let edits = r#"[[boss]]
id = "rev"
[[boss.timer]]
id = "broken"
duration_secs = "fast"
[[boss.timer]]
id = "leap"
chains_to = "gone"
[[boss.phases]]
id = "p1"
preceded_by = "p0"
[[boss.counters]]
id = "c"
name = "C"
increment_on = { type = "timer_expires", timer_id = "leep" }
[[boss.challenges]]
id = "ch"
name = "Ch"
metric = "damage"
conditions = [{ type = "phase", phase_ids = ["from_the_other_file", "p9"] }]
[[boss.entities]]
name = "Rev"
ids = [1]
hp_markers = [{ hp_percent = 50.0, label = "x", conditions = [{ type = "counter_compare", counter_id = "nope", value = 1 }] }]
"#;
    std::fs::write(mine.join("a.toml"), format!("{area}{edits}")).unwrap();
    let phase = "[[boss]]\nid = \"rev\"\n[[boss.phases]]\nid = \"from_the_other_file\"\nname = \"X\"\nstart_trigger = { type = \"combat_start\" }\n";
    std::fs::write(mine.join("b.toml"), format!("{area}{phase}")).unwrap();

    let report = check_path(&mine, Some(&ours)).unwrap();
    let broken: Vec<_> = report
        .problems
        .iter()
        .filter(|p| p.code == "unknown-reference")
        .map(|p| (p.line.unwrap(), p.item.as_str()))
        .collect();
    assert_eq!(
        broken,
        [
            (11, "rev timer leap"),
            (14, "rev phase p1"),
            (18, "rev counter c"),
            (23, "rev challenge ch"),
            (27, "rev entity Rev"),
        ],
        "{:#?}",
        report.problems
    );
}

#[test]
fn what_a_players_file_breaks_or_misspells_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let bundled = dir.path().join("ours");
    std::fs::create_dir_all(&bundled).unwrap();
    let ours = bundled.join("ours.toml");
    let area = "[area]\nname = \"Op\"\narea_id = 7\n";
    let bosses = r#"[[boss]]
id = "rev"
name = "Rev"
[[boss.entities]]
name = "Revan, Reborn"
ids = [1]
[[boss.entities.shields]]
label = "S"
total = 5
start_trigger = { type = "ability_cast", abilities = [1] }
end_trigger = { type = "combat_end" }
[[boss.timer]]
id = "leap"
name = "Leap"
trigger = { type = "combat_start" }
wait_for_ability = [5]
[[boss]]
id = "two"
name = "Two"
"#;
    std::fs::write(&ours, format!("{area}{bosses}")).unwrap();
    let found = |text: &str| {
        let path = dir.path().join("mine/mine.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("{area}{text}")).unwrap();
        codes(&check_path(&path, Some(&bundled)).unwrap())
    };
    let new = "name = \"N\"\ntrigger = { type = \"combat_start\" }\n";
    let on = |boss: &str, rest: &str| format!("[[boss]]\nid = \"{boss}\"\n{rest}");
    assert_eq!(
        found(&on("two", &format!("[[boss.timer]]\nid = \"leap\"\n{new}"))),
        [(Some(6), "duplicate-id")]
    );
    let resets = "[[boss.timer]]\nid = \"leap\"\nreset = [\"cancel_triger\", \"display_target\", \"audio.file\"]\n";
    assert_eq!(found(&on("rev", resets)), [(Some(8), "unknown-field")]);
    let link =
        "[[boss.timer]]\nid = \"n\"\nname = \"N\"\ntrigger = { type = \"timer_expires\", timer_id = \"leap\" }\n";
    assert_eq!(found(&on("rev", link)), [(Some(6), "dynamic-timer")]);
    let lists = "[[boss.phases]]\nid = \"a\"\nname = \"A\"\nstart_trigger = { type = \"combat_start\" }\n[[boss.phase]]\nid = \"b\"\nname = \"B\"\n";
    assert_eq!(found(&on("rev", lists)), [(Some(10), "invalid")]);
    let entity = "[[boss.entities]]\nname = \"Revan, Rebron\"\npushes_at = 5.0\n";
    assert_eq!(found(&on("rev", entity)), [(Some(6), "never-fires")]);
    assert_eq!(found(&on("rev", &entity.replace("Revan, Rebron", "Revan, Reborn"))), []);
    let shield = "[[boss.entities]]\nname = \"Revan, Reborn\"\nshields = [{ label = \"x\" }]\n";
    assert!(
        found(&on("rev", shield))
            .iter()
            .all(|(line, code)| *line == Some(8) && *code == "invalid")
    );
    assert_eq!(
        found(&on("rev", "encounter_trigger_fallback_secs = nan\n")),
        [(Some(6), "bad-number")]
    );
    let twice = "[[boss.timer]]\nid = \"leap\"\nduration_secs = 3.0\n";
    assert_eq!(found(&on("rev", &twice.repeat(2))), [(Some(9), "duplicate-id")]);
}

#[test]
fn a_mistake_in_the_area_does_not_cost_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mine.toml");
    std::fs::write(
        &path,
        "[area]\narea_id = 7\narea_type = \"operations\"\n[[boss]]\nid = \"b\"\nname = \"B\"\n",
    )
    .unwrap();
    let report = check_path(&path, None).unwrap();
    assert!(
        !codes(&report).iter().any(|(_, code)| *code == "no-area"),
        "{:?}",
        report.problems
    );
    assert_eq!(crate::dsl::Layers::read([&path]).bosses.len(), 1);
}
