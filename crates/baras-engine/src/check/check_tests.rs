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
fn a_number_no_timer_can_use_refuses_the_file() {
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
            (Some(3), "ignored-field"),
            (Some(8), "unknown-field"),
            (Some(9), "never-fires"),
            (Some(12), "unknown-reference"),
        ]
    );
    assert!(
        report.notes[0].ends_with("merged into rev: +1 timer"),
        "{:?}",
        report.notes
    );
}
