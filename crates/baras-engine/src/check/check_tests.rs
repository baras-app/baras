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
