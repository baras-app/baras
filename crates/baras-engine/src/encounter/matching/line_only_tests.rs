//! Which phase, counter and victory triggers still need the raw line. Prints one row per boss and trigger:
//!
//!     BARAS_LOGS=<log or folder> cargo test --release -p baras-engine line_only -- --ignored --nocapture
//!
//! Left out: `encounter_trigger`, which only ever sees the line.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::trigger_eval::{FilterContext, check_event_trigger};
use crate::dsl::Trigger;
use crate::log::{CombatEvent, Log};
use crate::{Encounters, Engine};

struct LineOnly {
    line_number: u64,
    boss: String,
    trigger: String,
}

thread_local! {
    static FOUND: RefCell<Vec<LineOnly>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn note(trigger: &Trigger, event: &CombatEvent, ctx: &FilterContext) {
    if let Trigger::AnyOf { conditions } = trigger {
        let by_line = conditions.iter().filter(|c| check_event_trigger(c, event, Some(ctx)));
        return by_line.for_each(|c| note(c, event, ctx));
    }
    let boss = ctx.entities.iter().find(|e| e.is_boss).or(ctx.entities.first());
    let found = LineOnly {
        line_number: event.line_number,
        boss: boss.map(|e| e.name.clone()).unwrap_or_default(),
        trigger: format!("{trigger:?}"),
    };
    FOUND.with_borrow_mut(|all| all.push(found));
}

fn logs(path: PathBuf) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path];
    }
    let mut logs: Vec<_> = std::fs::read_dir(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    logs.sort();
    logs
}

#[test]
#[ignore = "reads the logs in BARAS_LOGS"]
fn triggers_that_matched_line_only() {
    let path = std::env::var_os("BARAS_LOGS").expect("BARAS_LOGS: a log or a folder of logs");
    let definitions = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");

    // A trigger is asked more than once per line
    let mut lines: BTreeMap<(String, String), BTreeSet<(String, u64)>> = BTreeMap::new();
    for path in logs(path.into()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let events = Log::open(&path).and_then(Log::events);
        let events = match events {
            Ok(events) => events,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        let mut engine = Engine::new().with_encounters(Encounters::folder(&definitions).unwrap());
        if let Err(e) = engine.run(events, |_, _| {}) {
            println!("{name}: {e}");
        }
        for found in FOUND.take() {
            lines
                .entry((found.boss, found.trigger))
                .or_default()
                .insert((name.clone(), found.line_number));
        }
    }

    for ((boss, trigger), at) in &lines {
        let (log, line) = at.first().expect("has the line that made it");
        println!("{:>6}  {boss}  {trigger}\n        first: {log}:{line}", at.len());
    }
    println!("{} triggers", lines.len());
}
