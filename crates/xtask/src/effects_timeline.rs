//! Replays a log through the `Engine` as if it were live and writes one line per observable tracker change.
//! Only public outputs are read, so an unchanged timeline means unchanged behavior across refactors.

use clap::Args;
use encoding_rs::WINDOWS_1252;
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;

use baras_core::log_folder::parse_log_filename;
use baras_engine::effects::DefinitionSet;
use baras_engine::log::LogParser;
use baras_engine::{CueKind, Effects, Encounters, Engine, GameTime, Settings, TimerScope};
use baras_types::EffectDefinition;

use crate::isolated::{Error, definitions_root};

#[derive(Args)]
pub struct EffectsTimelineArgs {
    /// Path to combat log file
    log: PathBuf,

    /// File to write the timeline to
    #[arg(long)]
    out: PathBuf,

    /// Folder holding `effects/` and `encounters/` (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,

    /// The player's alacrity in percent
    #[arg(long, default_value_t = 0.0)]
    alacrity: f32,
}

/// (definition id, source id, target id)
type Key = (String, i64, i64);

struct Snap {
    ends_at: Option<GameTime>,
    stacks: u8,
    displayed: bool,
}

#[derive(Default)]
struct Counts {
    apply: u32,
    expires: u32,
    stacks: u32,
    hide: u32,
    revive: u32,
    end: u32,
    alert: u32,
}

pub fn run(args: EffectsTimelineArgs) -> Result<(), Error> {
    let (log, out) = (&args.log, &args.out);
    let root = definitions_root(args.definitions.as_deref());

    let mut defs = DefinitionSet::new();
    defs.add_from_dir(&root.join("effects"));
    eprintln!("Loaded {} effect definitions from {}", defs.len(), root.display());

    let mut bytes = Vec::new();
    File::open(log)?.read_to_end(&mut bytes)?;
    let (content, _, _) = WINDOWS_1252.decode(&bytes);

    let session_date = log
        .file_name()
        .and_then(|f| f.to_str())
        .and_then(parse_log_filename)
        .map(|(_, dt)| dt)
        .unwrap_or_else(|| GameTime::from_log(jiff::ZonedDateTime::now().datetime()));
    let parser = LogParser::new(session_date);

    // This scope drops the timers' cues: only those of effects are left
    let encounters = Encounters::from_folder(root.join("encounters"))?.with_scope(TimerScope::ForPhases);
    let mut engine = Engine::new()
        .with_encounters(encounters)
        .with_effects(Effects::from_definitions(defs.clone()))
        .with_settings(Settings {
            alacrity_percent: args.alacrity,
            ..Default::default()
        });

    let mut w = BufWriter::new(File::create(out)?);
    let mut prev: BTreeMap<Key, Snap> = BTreeMap::new();
    let mut counts: BTreeMap<String, Counts> = BTreeMap::new();
    let mut countdowns_prev: Vec<String> = Vec::new();
    let mut lines_out: Vec<String> = Vec::new();

    let mut events = content
        .lines()
        .enumerate()
        .filter_map(|(line_num, line)| parser.parse_line(line_num as u64, line))
        .peekable();
    while let Some(event) = events.next() {
        let ts = event.timestamp;
        let now = ts;
        engine.push_live(event, now);
        // The game flushes a timestamp's lines together: tick once per timestamp, not per line.
        if events.peek().is_some_and(|next| next.timestamp == ts) {
            continue;
        }

        engine.tick(now);

        // ─── Cues ───────────────────────────────────────────────────────────
        // Countdown alerts re-fire every tick; record only when one starts.
        let mut countdowns: Vec<String> = Vec::new();
        let cues = engine.take_cues();
        let sounding: HashSet<String> = cues
            .iter()
            .filter(|cue| matches!(cue.kind, CueKind::Sound { .. }))
            .map(|cue| cue.id.clone())
            .collect();
        for cue in cues {
            match cue.kind {
                CueKind::Text(alert) if alert.remaining_secs.is_some() => {
                    if !countdowns_prev.contains(&cue.id) {
                        lines_out.push(format!("COUNTDOWN {}", cue.id));
                        counts.entry(cue.id.clone()).or_default().alert += 1;
                    }
                    countdowns.push(cue.id);
                }
                CueKind::Text(alert) if !sounding.contains(&cue.id) => {
                    lines_out.push(format!("TEXT {} text={:?}", cue.id, alert.text));
                    counts.entry(cue.id).or_default().alert += 1;
                }
                CueKind::Text(_) => {}
                CueKind::Sound { file } => {
                    lines_out.push(format!("SOUND {:?} file={file:?}", cue.speech));
                    counts.entry(cue.id).or_default().alert += 1;
                }
                CueKind::Countdown { seconds, .. } => lines_out.push(format!("COUNT {seconds}")),
            }
        }
        countdowns_prev = countdowns;

        for target in engine.take_new_targets() {
            lines_out.push(format!("REGISTER {} {}", target.name.as_str(), target.id));
        }

        // ─── Effect state diff ──────────────────────────────────────────────
        let mut next: BTreeMap<Key, Snap> = BTreeMap::new();
        for (def, e) in engine.effect_tracker().into_iter().flat_map(|t| t.active_effects()) {
            let key = (def.id.clone(), e.source_entity_id, e.target_entity_id);
            let snap = Snap {
                ends_at: e.ends_at,
                stacks: e.stacks,
                displayed: e.is_displayed(),
            };
            let label = || {
                format!(
                    "{} {}#{}>{}#{}",
                    def.id,
                    e.source_name.as_str(),
                    e.source_entity_id,
                    e.target_name.as_str(),
                    e.target_entity_id
                )
            };
            let c = counts.entry(def.id.clone()).or_default();
            match prev.get(&key) {
                None => {
                    c.apply += 1;
                    lines_out.push(format!(
                        "APPLY {} stacks={} expires={} shown={} text={:?}",
                        label(),
                        snap.stacks,
                        fmt_time(snap.ends_at),
                        snap.displayed,
                        e.display_text
                    ));
                }
                Some(old) => {
                    if old.ends_at != snap.ends_at {
                        c.expires += 1;
                        lines_out.push(format!("EXPIRES {} {}", label(), fmt_time(snap.ends_at)));
                    }
                    if old.stacks != snap.stacks {
                        c.stacks += 1;
                        lines_out.push(format!("STACKS {} {}", label(), snap.stacks));
                    }
                    if old.displayed != snap.displayed {
                        if snap.displayed {
                            c.revive += 1;
                        } else {
                            c.hide += 1;
                        }
                        lines_out.push(format!(
                            "{} {}",
                            if snap.displayed { "REVIVE" } else { "HIDE" },
                            label()
                        ));
                    }
                }
            }
            next.insert(key, snap);
        }
        for key in prev.keys().filter(|k| !next.contains_key(*k)) {
            counts.entry(key.0.clone()).or_default().end += 1;
            lines_out.push(format!("END {} {}>{}", key.0, key.1, key.2));
        }
        prev = next;

        if !lines_out.is_empty() {
            // HashMap iteration order inside the tracker is arbitrary
            lines_out.sort();
            let stamp = ts.naive().strftime("%H:%M:%S%.3f");
            for l in lines_out.drain(..) {
                writeln!(w, "{stamp} {l}")?;
            }
        }
    }
    w.flush()?;

    print_coverage(&defs, &counts);
    Ok(())
}

fn fmt_time(t: Option<GameTime>) -> String {
    t.map_or_else(|| "-".to_string(), |t| t.naive().strftime("%H:%M:%S%.3f").to_string())
}

/// A zero row means this log can't confirm behavior on that code path.
fn print_coverage(defs: &DefinitionSet, counts: &BTreeMap<String, Counts>) {
    let paths: [(&str, fn(&EffectDefinition) -> bool); 8] = [
        ("single_instance", |d| d.single_instance_per_target),
        ("aoe_refresh", |d| d.is_aoe_refresh),
        ("aoe_immediate", |d| d.aoe_refresh_immediate),
        ("refresh_by_name", |d| {
            d.refresh_abilities
                .iter()
                .any(|r| matches!(r.ability(), baras_types::AbilitySelector::Name(_)))
        }),
        ("dot_tracker", |d| d.displays_on(baras_types::DisplayTarget::DotTracker)),
        ("modifiers", |d| !d.modifiers.is_empty()),
        ("refreshed_on_modify", |d| d.is_refreshed_on_modify),
        ("alert_on_start", |d| {
            d.alerts.iter().any(|a| a.on == baras_types::AlertMoment::Start)
        }),
    ];

    eprintln!(
        "{:<20} {:>5} {:>8} {:>8} {:>7} {:>6}",
        "path", "defs", "applies", "changes", "alerts", "ends"
    );
    for (name, pred) in paths {
        let (mut n, mut apply, mut changes, mut alerts, mut ends) = (0, 0, 0, 0, 0);
        for def in defs.enabled().filter(|d| pred(d)) {
            if let Some(c) = counts.get(&def.id) {
                n += 1;
                apply += c.apply;
                changes += c.expires + c.stacks + c.hide + c.revive;
                alerts += c.alert;
                ends += c.end;
            }
        }
        eprintln!("{name:<20} {n:>5} {apply:>8} {changes:>8} {alerts:>7} {ends:>6}");
    }
}
