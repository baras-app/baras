//! Dev CLI over combat logs: effect-tracker timelines (`--effects-timeline`),
//! boss map pages (`--map-pages`) and a boss timer replay (`--boss`).
//!
//! DEPRECATED: the boss timer replay. It drives the timers with its own copy
//! of the live loop (`ParsingSession`), which has drifted: no shield triggers
//! on timer events, no ticks between log lines. The app's Replay tab runs the
//! real pipeline (`baras_core::timers::replay_timers`); use that instead and
//! do not extend this path.

mod effects_timeline;
mod map_pages;
mod output;
mod page_alpha;
mod replay;
mod verification;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use encoding_rs::WINDOWS_1252;

use chrono::NaiveDateTime;
use clap::{Parser, ValueEnum};

use baras_core::boss::{
    BossEncounterDefinition, ChallengeContext, EntityInfo, load_bosses_from_dir, load_bosses_with_custom,
};
use baras_core::combat_log::{CombatEvent, EntityType, LogParser};
use baras_core::context::resolve;
use baras_core::encounter::ChallengeTracker;
use baras_core::encounter::combat::ActiveBoss;
use baras_core::encounter::entity_info::NpcInfo;
use baras_core::game_data::{effect_id, effect_type_id};
use baras_core::signal_processor::{
    EventProcessor, GameSignal, SignalHandler, check_counter_signal_triggers, check_counter_timer_triggers,
    check_entity_phase_transitions, check_timer_phase_transitions,
};
use baras_core::state::SessionCache;
use baras_core::timers::TimerManager;

use crate::output::{CliOutput, OutputLevel};
use crate::replay::{LagSimulator, VirtualClock};
use crate::verification::{CheckpointVerifier, Expectations};

// ═══════════════════════════════════════════════════════════════════════════════
// CLI Arguments
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
enum ReplayMode {
    /// 1x speed with actual timing delays
    Realtime,
    /// Fast replay with virtual time (default)
    #[default]
    Accelerated,
}

#[derive(Parser, Debug)]
#[command(name = "baras-validate")]
#[command(about = "Validate timer definitions against combat logs")]
#[command(version)]
struct Args {
    /// Path to combat log file
    #[arg(short, long)]
    log: PathBuf,

    /// Boss ID to validate (e.g., "sword_squadron")
    #[arg(short, long, required_unless_present_any = ["effects_timeline", "map_pages"])]
    boss: Option<String>,

    /// Print the map pages each boss fight in the log used, as `boss id<TAB>image`
    /// lines (no boss needed). Takes the maps repository's `pages.v2.toml`.
    #[arg(long)]
    map_pages: Option<PathBuf>,

    /// Replay the whole log through the effect tracker and write its timeline
    /// here (no boss needed). `--definitions` then points at the definitions
    /// root holding `effects/` and `encounters/`.
    #[arg(long)]
    effects_timeline: Option<PathBuf>,

    /// Path to definitions directory (defaults to bundled)
    #[arg(short, long)]
    definitions: Option<PathBuf>,

    // ─────────────────────────────────────────────────────────────────────────
    // Replay Mode
    // ─────────────────────────────────────────────────────────────────────────
    /// Replay mode
    #[arg(long, value_enum, default_value_t = ReplayMode::Accelerated)]
    mode: ReplayMode,

    /// Custom speed multiplier (overrides --mode)
    #[arg(long)]
    speed: Option<f32>,

    /// Simulate file I/O lag for realistic timing
    #[arg(long)]
    simulate_lag: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Output Mode
    // ─────────────────────────────────────────────────────────────────────────
    /// Quiet mode: summary only
    #[arg(short, long)]
    quiet: bool,

    /// Full mode: show all events (counters, alerts, deaths, challenges, boss HP)
    #[arg(short, long)]
    full: bool,

    /// Verbose mode: show all events including non-timer signals
    #[arg(short, long)]
    verbose: bool,

    /// Show all abilities from boss entities (not just untracked)
    #[arg(long)]
    all_abilities: bool,

    /// Show all entities seen in the log
    #[arg(long)]
    all_entities: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Encounter Selection
    // ─────────────────────────────────────────────────────────────────────────
    /// Only show a specific encounter by number (1-indexed)
    #[arg(long, conflicts_with = "latest")]
    encounter: Option<usize>,

    /// Only show the latest (last) encounter
    #[arg(long, conflicts_with = "encounter")]
    latest: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Verification
    // ─────────────────────────────────────────────────────────────────────────
    /// Path to expectations TOML file for checkpoint verification
    #[arg(long)]
    expect: Option<PathBuf>,

    // ─────────────────────────────────────────────────────────────────────────
    // Debug
    // ─────────────────────────────────────────────────────────────────────────
    /// Start at specific combat time (MM:SS or seconds)
    #[arg(long)]
    start_at: Option<String>,

    /// Stop at specific combat time (MM:SS or seconds)
    #[arg(long)]
    stop_at: Option<String>,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tracking State
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Default)]
struct EntitySeen {
    npc_id: i64,
    name: String,
    first_seen: Option<NaiveDateTime>,
    last_seen: Option<NaiveDateTime>,
    last_death: Option<NaiveDateTime>,
    death_count: u32,
    last_hp: Option<i64>,
    max_hp: Option<i64>,
}

#[derive(Debug, Default)]
struct AbilitySeen {
    ability_id: i64,
    name: String,
    count: u32,
    sources: HashSet<String>,
}

#[derive(Debug, Default)]
struct EffectSeen {
    apply_count: u32,
    remove_count: u32,
}

#[derive(Debug, Default)]
struct ValidationState {
    combat_start: Option<NaiveDateTime>,
    entities: HashMap<i64, EntitySeen>,
    abilities_from_bosses: HashMap<i64, AbilitySeen>,
    effects_on_players: HashMap<i64, EffectSeen>,
    tracked_ability_ids: HashSet<u64>,
    tracked_effect_ids: HashSet<u64>,
    boss_entity_ids: HashSet<i64>,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Main
// ═══════════════════════════════════════════════════════════════════════════════

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if let Some(out) = &args.effects_timeline {
        return effects_timeline::run(&args.log, args.definitions.as_deref(), out);
    }
    if let Some(index) = &args.map_pages {
        return map_pages::run(&args.log, args.definitions.as_deref(), index);
    }
    eprintln!(
        "warning: the boss timer replay is deprecated and prone to drift from the app; \
         use the Replay tab's Timers box instead"
    );
    let boss_id = args.boss.clone().unwrap_or_default();

    // Determine output level
    let output_level = if args.quiet {
        OutputLevel::Quiet
    } else if args.verbose {
        OutputLevel::Verbose
    } else if args.full {
        OutputLevel::Normal
    } else {
        OutputLevel::Timers
    };
    let mut cli = CliOutput::new(output_level);

    // Determine speed multiplier
    let speed = args.speed.unwrap_or(match args.mode {
        ReplayMode::Realtime => 1.0,
        ReplayMode::Accelerated => 0.0, // Instant
    });

    // Parse time bounds
    let start_at_secs = args.start_at.as_ref().map(|s| parse_time_arg(s)).transpose()?;
    let stop_at_secs = args.stop_at.as_ref().map(|s| parse_time_arg(s)).transpose()?;

    // Load boss definitions
    // Resolve bundled definitions path (installed app or dev source tree)
    let def_path = args.definitions.clone().unwrap_or_else(|| {
        // Windows: installed app resources (NSIS currentUser install)
        if let Some(local_data) = dirs::data_local_dir() {
            let installed = local_data.join("BARAS").join("definitions").join("encounters");
            if installed.exists() {
                return installed;
            }
        }
        // Dev fallback: relative to source tree
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("core/definitions/encounters")
    });

    // User custom definitions directory (overlays + standalone encounters)
    let user_dir = baras_core::paths::config_dir().map(|p| p.join("definitions").join("encounters"));

    // Load bundled definitions, merging with user custom overlays per-file
    let mut all_bosses: Vec<BossEncounterDefinition> = Vec::new();
    walk_and_load_definitions(&def_path, user_dir.as_deref(), &mut all_bosses)?;

    // Also load standalone user-created definitions (skip _custom overlays, those are already merged)
    if let Some(ref ud) = user_dir
        && ud.exists()
    {
        let user_standalone = load_bosses_from_dir(ud)?;
        for boss in user_standalone {
            if !all_bosses.iter().any(|b| b.id == boss.id) {
                all_bosses.push(boss);
            }
        }
    }

    let bosses: Vec<&BossEncounterDefinition> = all_bosses.iter().collect();

    // Find the requested boss
    let boss_def = bosses
        .iter()
        .find(|b| b.id.eq_ignore_ascii_case(&boss_id))
        .ok_or_else(|| {
            format!(
                "Boss '{}' not found. Available: {}",
                boss_id,
                bosses.iter().map(|b| b.id.as_str()).collect::<Vec<_>>().join(", ")
            )
        })?;

    eprintln!("Validating: {} ({})", boss_def.name, boss_def.area_name);
    eprintln!(
        "Mode: {} (speed: {}x)",
        if speed == 0.0 { "accelerated" } else { "realtime" },
        if speed == 0.0 {
            "instant".to_string()
        } else {
            format!("{:.1}", speed)
        }
    );

    // Load expectations for verification (if provided)
    let mut verifier = if let Some(expect_path) = &args.expect {
        let expectations = Expectations::load(expect_path)?;
        if expectations.meta.boss_id != boss_def.id {
            eprintln!(
                "Warning: expectations file is for '{}' but validating '{}'",
                expectations.meta.boss_id, boss_def.id
            );
        }
        Some(CheckpointVerifier::new(expectations))
    } else {
        None
    };

    // Build tracking state
    let mut state = ValidationState::default();
    populate_tracked_ids(&mut state, boss_def);

    // Parse log file with Windows-1252 encoding (SWTOR uses this for non-ASCII characters)
    let mut file = File::open(&args.log)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let (content, _, _) = WINDOWS_1252.decode(&bytes);
    let lines: Vec<&str> = content.lines().collect();

    if lines.is_empty() {
        return Err("Log file is empty or unreadable".into());
    }

    let session_date = extract_session_date(lines[0])?;
    let parser = LogParser::new(session_date);

    // Resolve encounter filter (--encounter N or --latest)
    if let Some(n) = args.encounter {
        if n == 0 {
            return Err("--encounter must be 1 or greater (1-indexed)".into());
        }
        cli.set_encounter_filter(n as u32);
        eprintln!("Filtering: encounter #{}", n);
    } else if args.latest {
        // Pre-scan to count boss encounters so we can show only the last one
        let total = count_boss_encounters(&lines, &parser, &state.boss_entity_ids);
        if total == 0 {
            eprintln!("Warning: no boss encounters found in log");
        } else {
            cli.set_encounter_filter(total);
            eprintln!("Filtering: latest encounter (#{} of {})", total, total);
        }
    }

    // Initialize processing components
    let mut processor = EventProcessor::new();
    let mut cache = SessionCache::default();
    let mut timer_manager = TimerManager::new();

    let boss_defs = vec![(*boss_def).clone()];
    cache.load_boss_definitions(boss_defs.clone(), false);
    timer_manager.load_boss_definitions(boss_defs);

    // Initialize challenge tracker
    let mut challenge_tracker = ChallengeTracker::new();
    let boss_npc_ids: Vec<i64> = boss_def
        .entities
        .iter()
        .filter(|e| e.is_boss)
        .flat_map(|e| e.ids.iter().copied())
        .collect();
    challenge_tracker.start(
        boss_def.challenges.clone(),
        boss_def.entities.clone(),
        boss_npc_ids.clone(),
        session_date,
        None, // No difficulty context in validation mode
    );

    // Owned state the per-event `ChallengeContext` borrows from
    let mut challenge_phase: Option<String> = None;
    let mut challenge_counters: hashbrown::HashMap<String, u32> = hashbrown::HashMap::new();
    let mut challenge_npcs: hashbrown::HashMap<i64, NpcInfo> = hashbrown::HashMap::new();

    // Track player names for challenge breakdown
    let mut player_names: HashMap<i64, String> = HashMap::new();

    // Timing components
    let mut clock: Option<VirtualClock> = None;
    let mut lag_sim = if args.simulate_lag {
        LagSimulator::new()
    } else {
        LagSimulator::disabled()
    };

    let mut event_count = 0;
    let mut local_player_id: i64 = 0;
    let mut kill_target_death_time: Option<NaiveDateTime> = None;

    for (line_num, line) in lines.iter().enumerate() {
        let Some(event) = parser.parse_line(line_num as u64, line) else {
            continue;
        };

        event_count += 1;

        // Initialize clock on first event (or first combat start)
        if clock.is_none() {
            clock = Some(VirtualClock::new(event.timestamp, speed));
        }
        let clock = clock.as_mut().unwrap();

        // Calculate combat time for filtering
        let combat_time_secs = if let Some(start) = state.combat_start {
            (event.timestamp - start).num_milliseconds() as f32 / 1000.0
        } else {
            0.0
        };

        // Apply time bounds
        if let Some(start) = start_at_secs
            && combat_time_secs < start
        {
            continue;
        }
        if let Some(stop) = stop_at_secs
            && combat_time_secs > stop
        {
            break;
        }

        // Advance virtual clock (sleeps in realtime mode)
        clock.advance_to(event.timestamp);

        // Apply simulated lag
        let _lag = lag_sim.next_lag();

        // Process event
        let (signals, _processed_event, _) = processor.process_event(event.clone(), &mut cache);

        // Detect local player
        if local_player_id == 0 {
            if event.source_entity.entity_type == EntityType::Player {
                local_player_id = event.source_entity.log_id;
                timer_manager.set_local_player_id(local_player_id);
            } else if event.target_entity.entity_type == EntityType::Player {
                local_player_id = event.target_entity.log_id;
                timer_manager.set_local_player_id(local_player_id);
            }
        }

        // Set active_boss on encounter before timer processing
        // (AreaEntered is now handled by the processor automatically)
        for signal in &signals {
            if let GameSignal::BossEncounterDetected {
                definition_id,
                boss_name,
                entity_id,
                ..
            } = signal
                && let Some(enc) = cache.current_encounter_mut()
            {
                enc.set_boss(ActiveBoss {
                    definition_id: definition_id.clone(),
                    name: boss_name.clone(),
                    entity_id: *entity_id,
                    max_hp: 0,
                    current_hp: 0,
                });
            }
        }

        // Update timer snapshot on encounter so timer_time_remaining conditions
        // see current timer state (using game time, not wall clock)
        let snapshot = timer_manager.timer_remaining_snapshot_at(event.timestamp);
        if let Some(enc) = cache.current_encounter_mut() {
            enc.update_timer_snapshot(snapshot);
        }

        // ─── Step 1: Dispatch signals to timer manager (batch) ───
        // Snapshot active timer names before dispatch (so expire/cancel can show display names)
        let timer_names: HashMap<String, String> = timer_manager
            .active_timers()
            .iter()
            .map(|t| (t.definition_id.clone(), t.name.clone()))
            .collect();

        let encounter = cache.current_encounter();
        let mut expired_timer_ids: Vec<String> = Vec::new();
        let mut canceled_timer_ids: Vec<String> = Vec::new();
        let mut started_timer_ids: Vec<String> = Vec::new();
        let mut queued_timer_ids: Vec<String> = Vec::new();
        let mut removed_queued_timer_ids: Vec<String> = Vec::new();

        timer_manager.handle_signals(&signals, encounter);
        expired_timer_ids.extend(timer_manager.batch_expired_timer_ids().iter().cloned());
        canceled_timer_ids.extend(timer_manager.batch_canceled_timer_ids().iter().cloned());
        started_timer_ids.extend(timer_manager.batch_started_timer_ids().iter().cloned());
        queued_timer_ids.extend(timer_manager.batch_queued_timer_ids().iter().cloned());
        removed_queued_timer_ids.extend(timer_manager.batch_removed_queued_timer_ids().iter().cloned());

        // ─── Step 2: Timer feedback loop (mirrors live process_timer_feedback_loop) ───
        // Timer events → counter/phase triggers → dispatch new signals → repeat until quiescent.
        let mut feedback_signals: Vec<GameSignal> = Vec::new();
        {
            // Current iteration's timer events (starts from initial dispatch, then narrows
            // to only new events from each feedback iteration)
            let mut iter_expired = expired_timer_ids.clone();
            let mut iter_started = started_timer_ids.clone();
            let mut iter_canceled = canceled_timer_ids.clone();

            for _iteration in 0..10 {
                if iter_expired.is_empty() && iter_started.is_empty() && iter_canceled.is_empty() {
                    break;
                }

                let mut new_signals = Vec::new();

                // Counter triggers from timer events
                new_signals.extend(check_counter_timer_triggers(
                    &iter_expired,
                    &iter_started,
                    &iter_canceled,
                    &mut cache,
                    event.timestamp,
                ));

                // Phase triggers from timer events
                new_signals.extend(check_timer_phase_transitions(
                    &iter_expired,
                    &iter_started,
                    &iter_canceled,
                    &mut cache,
                    event.timestamp,
                ));

                // Inner counter↔phase fixed-point loop on new signals
                if !new_signals.is_empty() {
                    let mut watermark = 0;
                    for _ in 0..10 {
                        let w = new_signals.len();
                        if w == watermark {
                            break;
                        }
                        let slice = &new_signals[watermark..];
                        watermark = w;

                        // Phase transitions from counter/signal changes
                        new_signals.extend(check_entity_phase_transitions(&mut cache, slice, event.timestamp));

                        // Counter reactions to new phase/counter signals
                        let new_slice = &new_signals[watermark..];
                        new_signals.extend(check_counter_signal_triggers(&mut cache, new_slice, event.timestamp));
                    }
                }

                if new_signals.is_empty() {
                    break;
                }

                // Dispatch new signals back to timer manager
                let encounter = cache.current_encounter();
                timer_manager.handle_signals(&new_signals, encounter);

                // Read this iteration's new timer events
                iter_expired = timer_manager.batch_expired_timer_ids().to_vec();
                iter_started = timer_manager.batch_started_timer_ids().to_vec();
                iter_canceled = timer_manager.batch_canceled_timer_ids().to_vec();

                // Accumulate into totals for output
                expired_timer_ids.extend(iter_expired.iter().cloned());
                started_timer_ids.extend(iter_started.iter().cloned());
                canceled_timer_ids.extend(iter_canceled.iter().cloned());
                queued_timer_ids.extend(timer_manager.batch_queued_timer_ids().iter().cloned());
                removed_queued_timer_ids.extend(timer_manager.batch_removed_queued_timer_ids().iter().cloned());

                // Collect feedback signals for output
                feedback_signals.extend(new_signals);
            }
        }

        // Collect fired alerts AFTER feedback loop (so cascade-triggered alerts are included)
        let fired_alerts = timer_manager.take_fired_alerts();

        // Track entities, abilities, effects
        track_event(&mut state, &event, boss_def);

        // Update boss HP for CLI display (per-encounter)
        for entity in [&event.source_entity, &event.target_entity] {
            if entity.entity_type == EntityType::Npc
                && state.boss_entity_ids.contains(&entity.class_id)
                && entity.health.1 > 0
            {
                let name = resolve(entity.name).to_string();
                cli.update_boss_hp(&name, entity.class_id, entity.health.0 as i64, entity.health.1 as i64);
            }
        }

        // ─── Step 3: Output state changes first (phases, counters, deaths, combat) ───

        for signal in &signals {
            match signal {
                GameSignal::AreaEntered { difficulty_id, .. } => {
                    if let Some(enc) = cache.current_encounter_mut() {
                        enc.difficulty = baras_core::Difficulty::from_difficulty_id(*difficulty_id);
                    }
                }
                GameSignal::CombatStarted { timestamp, .. } => {
                    state.combat_start = Some(*timestamp);
                    cli.combat_start(*timestamp);
                    challenge_tracker.start(
                        boss_def.challenges.clone(),
                        boss_def.entities.clone(),
                        boss_npc_ids.clone(),
                        *timestamp,
                        None, // No difficulty context in validation mode
                    );
                    if let Some(enc) = cache.current_encounter_mut() {
                        enc.area_id = Some(boss_def.area_id);
                        enc.area_name = Some(boss_def.area_name.clone());
                    }
                }
                GameSignal::CombatEnded { timestamp, .. } => {
                    let duration = if let Some(start) = state.combat_start {
                        (*timestamp - start).num_milliseconds() as f32 / 1000.0
                    } else {
                        0.0
                    };
                    challenge_tracker.set_duration(duration);
                    let challenge_snapshot = challenge_tracker.snapshot();
                    cli.combat_end(*timestamp, duration, &challenge_snapshot);
                }
                GameSignal::BossEncounterDetected {
                    definition_id,
                    boss_name,
                    entity_id,
                    timestamp,
                    ..
                } => {
                    cli.boss_detected(*timestamp, boss_name);

                    if let Some(enc) = cache.current_encounter_mut() {
                        enc.set_boss(ActiveBoss {
                            definition_id: definition_id.clone(),
                            name: boss_name.clone(),
                            entity_id: *entity_id,
                            max_hp: 0,
                            current_hp: 0,
                        });
                    }
                }
                GameSignal::PhaseChanged {
                    old_phase,
                    new_phase,
                    timestamp,
                    ..
                } => {
                    cli.phase_change(*timestamp, old_phase.as_deref(), new_phase);
                    challenge_phase = Some(new_phase.clone());
                    challenge_tracker.set_phase(new_phase, *timestamp);
                }
                GameSignal::PhaseEndTriggered { phase_id, timestamp } => {
                    cli.phase_end_triggered(*timestamp, phase_id);
                }
                GameSignal::CounterChanged {
                    counter_id,
                    old_value,
                    new_value,
                    timestamp,
                    ..
                } => {
                    cli.counter_change(*timestamp, counter_id, *old_value, *new_value);
                    challenge_counters.insert(counter_id.clone(), *new_value);
                }
                GameSignal::EntityDeath {
                    npc_id,
                    entity_name,
                    timestamp,
                    ..
                } => {
                    let is_kill_target = boss_def
                        .entities
                        .iter()
                        .any(|e| e.is_kill_target && e.ids.contains(npc_id));

                    if is_kill_target {
                        kill_target_death_time = Some(*timestamp);
                    }

                    cli.entity_death(*timestamp, entity_name, *npc_id, is_kill_target);

                    if let Some(entity) = state.entities.get_mut(npc_id) {
                        entity.death_count += 1;
                        entity.last_seen = Some(*timestamp);
                        entity.last_death = Some(*timestamp);
                        entity.last_hp = Some(0);
                    } else {
                        state.entities.insert(
                            *npc_id,
                            EntitySeen {
                                npc_id: *npc_id,
                                name: entity_name.clone(),
                                first_seen: None,
                                last_seen: Some(*timestamp),
                                last_death: Some(*timestamp),
                                death_count: 1,
                                last_hp: Some(0),
                                max_hp: None,
                            },
                        );
                    }
                }
                _ => {}
            }
        }

        // Output feedback loop signals (counter/phase changes from timer cascades)
        for signal in &feedback_signals {
            match signal {
                GameSignal::CounterChanged {
                    counter_id,
                    old_value,
                    new_value,
                    timestamp,
                    ..
                } => {
                    cli.counter_change(*timestamp, counter_id, *old_value, *new_value);
                    challenge_counters.insert(counter_id.clone(), *new_value);
                }
                GameSignal::PhaseChanged {
                    old_phase,
                    new_phase,
                    timestamp,
                    ..
                } => {
                    cli.phase_change(*timestamp, old_phase.as_deref(), new_phase);
                    challenge_phase = Some(new_phase.clone());
                    challenge_tracker.set_phase(new_phase, *timestamp);
                }
                GameSignal::PhaseEndTriggered { phase_id, timestamp } => {
                    cli.phase_end_triggered(*timestamp, phase_id);
                }
                _ => {}
            }
        }

        // ─── Step 4: Output timer events (after state changes) ───

        // Build sets for routing: queued timers show as READY, not EXPIRED;
        // removed-queued timers show as QUEUE CLEARED, not CANCELED.
        let queued_set: std::collections::HashSet<&str> = queued_timer_ids.iter().map(|s| s.as_str()).collect();
        let removed_queued_set: std::collections::HashSet<&str> =
            removed_queued_timer_ids.iter().map(|s| s.as_str()).collect();

        // Log expired timers — skip those that went to READY (handled below)
        for expired_id in &expired_timer_ids {
            if queued_set.contains(expired_id.as_str()) {
                continue;
            }
            let name = timer_names
                .get(expired_id)
                .map(|s| s.as_str())
                .or_else(|| timer_manager.definition_name(expired_id))
                .unwrap_or(expired_id);
            cli.timer_expire(event.timestamp, name, expired_id);
        }

        // Log timers that transitioned to READY state
        for queued_id in &queued_timer_ids {
            let name = timer_names
                .get(queued_id)
                .map(|s| s.as_str())
                .or_else(|| timer_manager.definition_name(queued_id))
                .unwrap_or(queued_id);
            cli.timer_queued(event.timestamp, name, queued_id);
        }

        // Log canceled timers — skip those cleared from queue (handled below)
        for canceled_id in &canceled_timer_ids {
            if removed_queued_set.contains(canceled_id.as_str()) {
                continue;
            }
            let name = timer_names
                .get(canceled_id)
                .map(|s| s.as_str())
                .or_else(|| timer_manager.definition_name(canceled_id))
                .unwrap_or(canceled_id);
            cli.timer_cancel(event.timestamp, name, canceled_id);
        }

        // Log timers cleared from READY state by queue_remove_trigger
        for removed_id in &removed_queued_timer_ids {
            let name = timer_names
                .get(removed_id)
                .map(|s| s.as_str())
                .or_else(|| timer_manager.definition_name(removed_id))
                .unwrap_or(removed_id);
            cli.timer_queue_cleared(event.timestamp, name, removed_id);
        }

        // Log new/restarted timers
        // Look up from active timers first, fall back to definitions for timers
        // that started and expired/canceled within the same signal batch.
        for started_id in &started_timer_ids {
            if let Some(timer) = timer_manager
                .active_timers()
                .iter()
                .find(|t| &t.definition_id == started_id)
            {
                cli.timer_start(
                    event.timestamp,
                    &timer.name,
                    timer.duration.as_secs_f32(),
                    &timer.definition_id,
                );
            } else if let Some(name) = timer_manager.definition_name(started_id) {
                // Timer already expired/canceled in the same batch — use definition
                let duration = timer_manager.definition_duration(started_id).unwrap_or(0.0);
                cli.timer_start(event.timestamp, name, duration, started_id);
            }

            if let Some(ref mut v) = verifier {
                v.record_timer_start(started_id, combat_time_secs);
            }
        }

        // Log alerts
        for alert in fired_alerts {
            cli.alert(event.timestamp, &alert.name, &alert.text);

            if let Some(ref mut v) = verifier {
                v.record_alert(&alert.id);
            }
        }

        // Track player names
        if event.source_entity.entity_type == EntityType::Player {
            player_names
                .entry(event.source_entity.log_id)
                .or_insert_with(|| resolve(event.source_entity.name).to_string());
        }

        // Process damage events through challenge tracker
        if event.effect.effect_id == effect_id::DAMAGE {
            let source = entity_to_info(&event.source_entity, local_player_id);
            let target = entity_to_info(&event.target_entity, local_player_id);
            let damage = event.details.dmg_effective as i64;

            if let Some(npc_id) = target.npc_id
                && event.target_entity.health.1 > 0
            {
                challenge_npcs.insert(
                    npc_id,
                    NpcInfo {
                        current_hp: event.target_entity.health.0,
                        max_hp: event.target_entity.health.1,
                        ..Default::default()
                    },
                );
            }

            let absorbed = event.details.dmg_absorbed as i64;
            challenge_tracker.process_damage(
                &ChallengeContext {
                    current_phase: challenge_phase.as_deref(),
                    counters: &challenge_counters,
                    npcs: &challenge_npcs,
                    boss_npc_ids: &boss_npc_ids,
                },
                &source,
                &target,
                event.action.action_id as u64,
                damage,
                absorbed,
                event.timestamp,
            );
        }

        // Check verification checkpoints
        if let Some(ref mut v) = verifier {
            let active_timers: Vec<(String, f32)> = timer_manager
                .active_timers()
                .iter()
                .map(|t| (t.definition_id.clone(), t.remaining_secs(event.timestamp)))
                .collect();

            if let Some(result) = v.check_time(combat_time_secs, &active_timers) {
                if result.passed {
                    eprintln!("  [PASS] Checkpoint at {:.1}s", result.at_secs);
                } else {
                    eprintln!("  [FAIL] Checkpoint at {:.1}s:", result.at_secs);
                    for failure in &result.failures {
                        eprintln!("         - {}", failure);
                    }
                }
            }
        }
    }

    // Finalize challenge tracker
    let end_time = kill_target_death_time.or_else(|| state.entities.values().filter_map(|e| e.last_seen).max());

    let combat_duration = if let (Some(start), Some(end)) = (state.combat_start, end_time) {
        (end - start).num_milliseconds() as f32 / 1000.0
    } else {
        0.0
    };

    if let Some(end) = end_time {
        challenge_tracker.finalize(end, combat_duration);
    } else {
        challenge_tracker.set_duration(combat_duration);
    }

    // Print verification summary
    let checkpoint_result = verifier.map(|v| {
        let result = v.finalize();
        (result.checkpoints_passed, result.checkpoints_total)
    });

    cli.print_summary(checkpoint_result);

    // Print detailed report (unless quiet)
    if !args.quiet {
        print_detailed_report(
            &args,
            &state,
            boss_def,
            event_count,
            &challenge_tracker,
            &player_names,
            output_level,
        );
    }

    // Exit with error code if verification failed
    if let Some((passed, total)) = checkpoint_result
        && passed != total
    {
        std::process::exit(1);
    }

    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Helpers
// ═══════════════════════════════════════════════════════════════════════════════

/// Quick pre-scan of the log to count how many boss encounters occur.
/// A "boss encounter" is a combat session where a boss entity NPC appears.
/// This avoids full signal processing — just parses events and checks entity IDs.
fn count_boss_encounters(lines: &[&str], parser: &LogParser, boss_entity_ids: &HashSet<i64>) -> u32 {
    let mut count = 0u32;
    let mut in_combat = false;
    let mut boss_seen_this_combat = false;

    for (line_num, line) in lines.iter().enumerate() {
        let Some(event) = parser.parse_line(line_num as u64, line) else {
            continue;
        };

        // Detect combat boundaries via the EnterCombat/ExitCombat effect IDs
        let eid = event.effect.effect_id;
        if eid == effect_id::ENTERCOMBAT {
            in_combat = true;
            boss_seen_this_combat = false;
        } else if eid == effect_id::EXITCOMBAT {
            in_combat = false;
        }

        // Check if a boss entity appears during combat
        if in_combat && !boss_seen_this_combat {
            for entity in [&event.source_entity, &event.target_entity] {
                if entity.entity_type == EntityType::Npc && boss_entity_ids.contains(&entity.class_id) {
                    boss_seen_this_combat = true;
                    count += 1;
                    break;
                }
            }
        }
    }

    count
}

fn parse_time_arg(s: &str) -> Result<f32, Box<dyn std::error::Error>> {
    if s.contains(':') {
        // Parse MM:SS format
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() != 2 {
            return Err(format!("Invalid time format '{}', expected MM:SS or seconds", s).into());
        }
        let mins: f32 = parts[0].parse()?;
        let secs: f32 = parts[1].parse()?;
        Ok(mins * 60.0 + secs)
    } else {
        // Parse as seconds
        Ok(s.parse()?)
    }
}

fn extract_session_date(first_line: &str) -> Result<NaiveDateTime, Box<dyn std::error::Error>> {
    let today = chrono::Local::now().naive_local().date();

    // Extract the timestamp from the first log line (format: [HH:MM:SS.mmm])
    // and use it as the session start time so the parser's midnight wraparound
    // detection works correctly for logs that span midnight.
    if let Some(start) = first_line.find('[')
        && let Some(end) = first_line.find(']')
    {
        let time_str = &first_line[start + 1..end];
        if let Ok(time) = chrono::NaiveTime::parse_from_str(time_str, "%H:%M:%S%.3f") {
            return Ok(today.and_time(time));
        }
    }

    Ok(today.and_hms_opt(0, 0, 0).unwrap())
}

fn entity_to_info(entity: &baras_core::combat_log::Entity, local_player_id: i64) -> EntityInfo {
    match entity.entity_type {
        EntityType::Player => EntityInfo {
            entity_id: entity.log_id,
            name: resolve(entity.name).to_string(),
            is_player: true,
            is_local_player: entity.log_id == local_player_id,
            is_current_target: false,
            npc_id: None,
        },
        EntityType::Npc | EntityType::Companion => EntityInfo {
            entity_id: entity.log_id,
            name: resolve(entity.name).to_string(),
            is_player: false,
            is_local_player: false,
            is_current_target: false,
            npc_id: Some(entity.class_id),
        },
        _ => EntityInfo::default(),
    }
}

fn populate_tracked_ids(state: &mut ValidationState, boss: &BossEncounterDefinition) {
    for timer in &boss.timers {
        match &timer.trigger {
            baras_core::timers::TimerTrigger::AbilityCast { abilities, .. } => {
                for selector in abilities {
                    if let baras_core::AbilitySelector::Id(id) = selector {
                        state.tracked_ability_ids.insert(*id);
                    }
                }
            }
            baras_core::timers::TimerTrigger::EffectApplied { effects, .. } => {
                for selector in effects {
                    if let baras_core::EffectSelector::Id(id) = selector {
                        state.tracked_effect_ids.insert(*id);
                    }
                }
            }
            baras_core::timers::TimerTrigger::EffectRemoved { effects, .. } => {
                for selector in effects {
                    if let baras_core::EffectSelector::Id(id) = selector {
                        state.tracked_effect_ids.insert(*id);
                    }
                }
            }
            _ => {}
        }
    }

    for entity in &boss.entities {
        if entity.is_boss {
            state.boss_entity_ids.extend(entity.ids.iter().copied());
        }
    }
}

fn track_event(state: &mut ValidationState, event: &CombatEvent, boss: &BossEncounterDefinition) {
    let source_name = resolve(event.source_entity.name).to_string();

    // Track NPC entities
    for entity in [&event.source_entity, &event.target_entity] {
        if entity.entity_type != EntityType::Npc || entity.class_id == 0 {
            continue;
        }
        let npc_id = entity.class_id;
        let name = resolve(entity.name).to_string();
        let (hp, max_hp) = (entity.health.0 as i64, entity.health.1 as i64);

        let entry = state.entities.entry(npc_id).or_insert_with(|| EntitySeen {
            npc_id,
            name: name.clone(),
            first_seen: Some(event.timestamp),
            last_seen: Some(event.timestamp),
            last_death: None,
            death_count: 0,
            last_hp: None,
            max_hp: None,
        });

        entry.last_seen = Some(event.timestamp);
        if max_hp > 0 {
            entry.last_hp = Some(hp);
            entry.max_hp = Some(max_hp);
        }
        if entry.first_seen.is_none() {
            entry.first_seen = Some(event.timestamp);
        }
    }

    // Track abilities from boss entities
    let is_boss_source = boss
        .entities
        .iter()
        .any(|e| e.is_boss && e.name.eq_ignore_ascii_case(&source_name))
        || state.boss_entity_ids.contains(&event.source_entity.class_id);

    if is_boss_source && event.action.action_id != 0 {
        let ability_id = event.action.action_id;
        let ability_name = resolve(event.action.name).to_string();

        let entry = state
            .abilities_from_bosses
            .entry(ability_id)
            .or_insert_with(|| AbilitySeen {
                ability_id,
                name: ability_name,
                count: 0,
                sources: HashSet::new(),
            });
        entry.count += 1;
        entry.sources.insert(source_name.clone());
    }

    // Track effects on players
    if event.target_entity.entity_type == EntityType::Player && event.effect.effect_id != 0 {
        let effect_id = event.effect.effect_id;

        let entry = state.effects_on_players.entry(effect_id).or_insert_with(|| EffectSeen {
            apply_count: 0,
            remove_count: 0,
        });

        let type_id = event.effect.type_id;
        if type_id == effect_type_id::APPLYEFFECT {
            entry.apply_count += 1;
        } else if type_id == effect_type_id::REMOVEEFFECT {
            entry.remove_count += 1;
        }
    }
}

fn format_combat_time(start: Option<NaiveDateTime>, ts: NaiveDateTime) -> String {
    if let Some(start) = start {
        let secs = (ts - start).num_milliseconds() as f32 / 1000.0;
        let mins = (secs / 60.0).floor() as u32;
        let secs = secs % 60.0;
        format!("{:02}:{:05.2}", mins, secs)
    } else {
        format!("{}", ts.format("%H:%M:%S"))
    }
}

fn print_detailed_report(
    args: &Args,
    state: &ValidationState,
    boss: &BossEncounterDefinition,
    event_count: usize,
    challenges: &ChallengeTracker,
    player_names: &HashMap<i64, String>,
    output_level: OutputLevel,
) {
    let log_name = args.log.file_name().unwrap_or_default().to_string_lossy();

    println!();
    println!("══════════════════════════════════════════════════════════════════════");
    println!("  VALIDATION DETAILS: {}", boss.name);
    println!("  Log: {} ({} events)", log_name, event_count);
    println!("══════════════════════════════════════════════════════════════════════");

    // Entities (only show with --all-entities flag)
    if args.all_entities {
        println!();
        println!("ENTITIES SEEN:");
        println!(
            "  {:20} {:30} {:12} {:6} {:12}",
            "NPC ID", "Name", "First Seen", "Deaths", "Last Death"
        );
        println!("  {}", "─".repeat(86));

        let mut entities: Vec<_> = state.entities.values().collect();
        entities.sort_by_key(|e| e.first_seen);

        for entity in &entities {
            let first_seen = entity
                .first_seen
                .map(|ts| format_combat_time(state.combat_start, ts))
                .unwrap_or_else(|| "?".to_string());
            let last_death = entity
                .last_death
                .map(|ts| format_combat_time(state.combat_start, ts))
                .unwrap_or_else(|| "-".to_string());
            println!(
                "  {:20} {:30} {:12} {:6} {:12}",
                entity.npc_id,
                truncate(&entity.name, 30),
                first_seen,
                entity.death_count,
                last_death
            );
        }
    }

    // Challenges (only with --full)
    let challenge_values = challenges.snapshot();
    if !challenge_values.is_empty() && output_level >= OutputLevel::Normal {
        println!();
        println!("CHALLENGES:");
        println!("  {:25} {:>15} {:>10} {:>12}", "Name", "Value", "Events", "DPS");
        println!("  {}", "─".repeat(65));

        for cv in &challenge_values {
            let phase_ids: Option<Vec<String>> = boss
                .challenges
                .iter()
                .find(|c| c.id == cv.id)
                .and_then(|c| c.phase_ids().map(|ids| ids.to_vec()));

            let duration = if let Some(ref phases) = phase_ids {
                phases.iter().map(|p| challenges.phase_duration(p)).sum::<f32>()
            } else {
                challenges.total_duration()
            };

            let dps = if duration > 0.0 {
                cv.value as f32 / duration
            } else {
                0.0
            };
            let dps_str = if dps > 0.0 {
                format!("{:.1}/s", dps)
            } else {
                "-".to_string()
            };

            println!(
                "  {:25} {:>15} {:>10} {:>12}",
                truncate(&cv.name, 25),
                format_number(cv.value),
                cv.event_count,
                dps_str
            );

            if let Some(phases) = phase_ids {
                let phase_str = phases.join(", ");
                println!("    └─ phases: {} ({:.1}s)", phase_str, duration);
            }

            if !cv.by_player.is_empty() {
                let mut players: Vec<_> = cv.by_player.iter().collect();
                players.sort_by(|a, b| b.1.cmp(a.1));

                for (entity_id, value) in players {
                    let name = player_names.get(entity_id).map(|s| s.as_str()).unwrap_or("Unknown");
                    let player_dps = if duration > 0.0 { *value as f32 / duration } else { 0.0 };
                    println!(
                        "      {:20} {:>12} {:>12.1}/s",
                        truncate(name, 20),
                        format_number(*value),
                        player_dps
                    );
                }
            }
        }
    }

    // Untracked abilities (only show with --all-abilities flag)
    if args.all_abilities {
        let untracked_abilities: Vec<_> = state.abilities_from_bosses.values().collect();

        if !untracked_abilities.is_empty() {
            println!();
            println!("ALL ABILITIES FROM BOSS ENTITIES:");
            println!("  {:20} {:30} {:6} {:20}", "ID", "Name", "Count", "Source");
            println!("  {}", "─".repeat(80));

            let mut abilities: Vec<_> = untracked_abilities;
            abilities.sort_by_key(|x| std::cmp::Reverse(x.count));

            for ability in abilities {
                let sources: Vec<_> = ability.sources.iter().take(2).cloned().collect();
                let sources_str = sources.join(", ");
                let tracked = if state.tracked_ability_ids.contains(&(ability.ability_id as u64)) {
                    " ✓"
                } else {
                    ""
                };
                println!(
                    "  {:20} {:30} {:6} {:20}{}",
                    ability.ability_id,
                    truncate(&ability.name, 30),
                    ability.count,
                    truncate(&sources_str, 20),
                    tracked
                );
            }
        }
    }

    println!();
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max - 1])
    }
}

fn format_number(n: i64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Recursively walk a definitions directory and load each TOML file,
/// merging with user custom overlays (_custom.toml) when present.
fn walk_and_load_definitions(
    dir: &std::path::Path,
    user_dir: Option<&std::path::Path>,
    bosses: &mut Vec<BossEncounterDefinition>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.exists() {
        return Err(format!("Definitions directory not found: {}", dir.display()).into());
    }

    walk_and_load_recursive(dir, user_dir, bosses);
    Ok(())
}

fn walk_and_load_recursive(
    dir: &std::path::Path,
    user_dir: Option<&std::path::Path>,
    bosses: &mut Vec<BossEncounterDefinition>,
) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!("Warning: failed to read directory {}: {}", dir.display(), e);
            return;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_and_load_recursive(&path, user_dir, bosses);
        } else if path.extension().is_some_and(|e| e == "toml") {
            match load_bosses_with_custom(&path, user_dir) {
                Ok(file_bosses) => bosses.extend(file_bosses),
                Err(e) => eprintln!("Warning: failed to load {}: {}", path.display(), e),
            }
        }
    }
}
