//! Plays a log as a live one and writes what the overlays would get, to compare two versions of the code

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use baras_core::context::GameTime;
use baras_core::log::{Log, Position};
use baras_core::{Encounters, Engine, GameSignal, Step};
use chrono::{NaiveDateTime, TimeDelta};

use super::{ChallengeEntry, CombatData, combat_data};
use crate::service::LiveSession;

const TICK: TimeDelta = TimeDelta::milliseconds(100);
const SAMPLE: TimeDelta = TimeDelta::milliseconds(500);

/// Only what changed since the sample before, so that a whole evening stays readable
struct Recording {
    out: BufWriter<File>,
    shown: BTreeMap<String, String>,
}

impl Recording {
    fn sample(&mut self, at: NaiveDateTime, moment: &str, data: Option<&CombatData>) {
        let fields = data.map(fields).unwrap_or_default();
        let at = at.format("%Y-%m-%d %H:%M:%S%.3f");
        if !moment.is_empty() {
            writeln!(self.out, "{at} ── {moment}").unwrap();
        }
        for key in self.shown.keys().filter(|key| !fields.contains_key(*key)) {
            writeln!(self.out, "{at} {key} gone").unwrap();
        }
        for (key, value) in &fields {
            if self.shown.get(key) != Some(value) {
                writeln!(self.out, "{at} {key} = {value}").unwrap();
            }
        }
        self.shown = fields;
    }

    fn step(&mut self, engine: &Engine, step: &Step) {
        let signals = step.before.iter().chain([step]).flat_map(|step| &step.signals);
        let moments: Vec<_> = signals
            .filter_map(|signal| match signal {
                GameSignal::CombatStarted { encounter_id, .. } => Some(format!("start of {encounter_id}")),
                GameSignal::CombatEnded { encounter_id, .. } => Some(format!("end of {encounter_id}")),
                _ => None,
            })
            .collect();
        let Some(now) = engine.now().filter(|_| !moments.is_empty()) else {
            return;
        };
        self.sample(now.naive(), &moments.join(", "), combat_data(engine).as_ref());
        if let Some(closed) = step.closed {
            // As a log just opened shows its last fight
            let mut opened = Engine::new();
            let checkpoint = engine.checkpoint(closed.opening, Position { byte: 0, line: 0 }, None);
            opened.resume(checkpoint, engine.fights().to_vec());
            self.sample(now.naive(), "opened here", combat_data(&opened).as_ref());
            self.sample(now.naive(), "live again", combat_data(engine).as_ref());
        }
    }
}

/// Everything in it, with a fixed order where a hash map gives none
fn fields(data: &CombatData) -> BTreeMap<String, String> {
    fn debug(value: &impl Debug) -> String {
        format!("{value:?}")
    }

    let CombatData {
        metrics,
        player_entity_id,
        encounter_time_secs,
        encounter_count,
        class_discipline,
        encounter_name,
        difficulty,
        challenges,
        current_phase,
        phase_time_secs,
        incoming_damage,
        is_warzone,
        enemy_frames,
        pvp_scorecard,
    } = data;
    let mut fields = BTreeMap::from([
        ("player_entity_id".to_string(), debug(player_entity_id)),
        ("encounter_time_secs".to_string(), debug(encounter_time_secs)),
        ("encounter_count".to_string(), debug(encounter_count)),
        ("class_discipline".to_string(), debug(class_discipline)),
        ("encounter_name".to_string(), debug(encounter_name)),
        ("difficulty".to_string(), debug(difficulty)),
        ("current_phase".to_string(), debug(current_phase)),
        ("phase_time_secs".to_string(), debug(phase_time_secs)),
        ("is_warzone".to_string(), debug(is_warzone)),
        ("pvp_scorecard".to_string(), debug(pvp_scorecard)),
        ("has_challenges".to_string(), debug(&challenges.is_some())),
    ]);
    let order: Vec<_> = metrics.iter().map(|player| player.entity_id).collect();
    fields.insert("metrics order".to_string(), debug(&order));
    for player in metrics {
        fields.insert(format!("metrics {}", player.entity_id), debug(player));
    }
    for (i, enemy) in enemy_frames.iter().enumerate() {
        fields.insert(format!("enemy_frames {i:02}"), debug(enemy));
    }
    let mut incoming = incoming_damage.clone();
    incoming.sort_by_key(|row| (Reverse(row.rate), Reverse(row.total), row.entity_id));
    for (i, row) in incoming.iter().enumerate() {
        fields.insert(format!("incoming_damage {i:02}"), debug(row));
    }
    if let Some(challenges) = challenges {
        fields.insert("challenges boss_name".to_string(), debug(&challenges.boss_name));
        fields.insert("challenges duration_secs".to_string(), debug(&challenges.duration_secs));
        let phases: BTreeMap<_, _> = challenges.phase_durations.iter().collect();
        fields.insert("challenges phase_durations".to_string(), debug(&phases));
        for (i, entry) in challenges.entries.iter().enumerate() {
            fields.insert(format!("challenges {i:02}"), debug(&in_order(entry)));
        }
    }
    fields
}

fn in_order(entry: &ChallengeEntry) -> ChallengeEntry {
    let mut entry = entry.clone();
    entry
        .by_player
        .sort_by_key(|player| (Reverse(player.value), player.entity_id));
    entry
}

fn free_ended_pulls(session: &mut LiveSession) {
    for pull in session.take_ended_pulls() {
        session.pull_written(pull.file);
    }
}

/// BARAS_COMBAT_DATA_LOG=<log> BARAS_COMBAT_DATA_OUT=<file to write>
#[test]
#[ignore = "needs BARAS_COMBAT_DATA_LOG and BARAS_COMBAT_DATA_OUT"]
fn record_combat_data() {
    let log = PathBuf::from(std::env::var("BARAS_COMBAT_DATA_LOG").expect("BARAS_COMBAT_DATA_LOG"));
    let out = std::env::var("BARAS_COMBAT_DATA_OUT").expect("BARAS_COMBAT_DATA_OUT");
    let encounters = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");
    let index = baras_core::boss::build_area_index(&encounters).expect("bundled definitions");
    let loader = Arc::new(move |area_id: i64| baras_core::boss::load_area_definitions(&index, area_id, None));
    let engine = Engine::new().with_encounters(Encounters::loader(loader));
    let mut session = LiveSession::new(log.clone(), PathBuf::new(), engine);
    let mut recording = Recording {
        out: BufWriter::new(File::create(out).expect("output file")),
        shown: BTreeMap::new(),
    };

    let mut ticked: Option<NaiveDateTime> = None;
    let mut sampled: Option<NaiveDateTime> = None;
    for event in Log::open(&log).expect("log").events().expect("date in the log's name") {
        let event = event.expect("readable line");
        let at = event.timestamp;
        while let Some(due) = ticked.map(|ticked| ticked + TICK).filter(|due| *due < at) {
            session.tick(GameTime::from_log(due), &mut |engine, step| {
                recording.step(engine, step)
            });
            ticked = Some(due);
            if sampled.is_none_or(|sampled| due >= sampled + SAMPLE) {
                recording.sample(due, "", combat_data(&session).as_ref());
                sampled = Some(due);
            }
        }
        ticked.get_or_insert(at);
        session.live_line(event, &mut |engine, step| recording.step(engine, step));
        free_ended_pulls(&mut session);
    }
    session.finish(&mut |engine, step| recording.step(engine, step));
    recording.out.flush().expect("output file");
}
