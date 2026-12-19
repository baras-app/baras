//! Standalone overlay demos, for working on rendering without the app.
//!
//! Run with: cargo run -p baras-overlay --example demo -- [OPTION]
//!
//!   --metric [N]  DPS meter with N players (default 4)
//!   --raid        8 raid frames in move mode
//!   --timers      Boss timer bars counting down
//!   --replay ...  One pull through the real timer replay; `--queue` adds the boss priority board

use std::time::{Duration, Instant};

use baras_core::context::{OverlayAppearanceConfig, TimerOverlayConfig};
use baras_overlay::{
    BossPriorityAbility, BossPriorityData, BossPriorityOverlay, BossPriorityRow, InteractionMode, MetricEntry,
    MetricOverlay, Overlay, OverlayConfig, PlayerRole, RaidEffect, RaidFrame, RaidOverlay, TimerData, TimerEntry,
    TimerOverlay, colors,
};
use baras_types::{ClassIconMode, RaidOverlaySettings};

fn window(namespace: &str, width: u32, height: u32) -> OverlayConfig {
    OverlayConfig {
        x: 300,
        y: 200,
        width,
        height,
        namespace: namespace.to_string(),
        snap_to_grid: true,
        click_through: false,
        target_monitor_id: None,
    }
}

/// Render at `fps` until the window closes; `tick` gets the seconds since start.
fn run<O: Overlay>(overlay: O, fps: u64, mut tick: impl FnMut(&mut O, f32)) {
    run_pair::<O, O>(overlay, None, fps, |overlay, _, elapsed| tick(overlay, elapsed));
}

/// `run` with an optional second window rendered on the same clock
fn run_pair<O: Overlay, P: Overlay>(
    mut overlay: O,
    mut second: Option<P>,
    fps: u64,
    mut tick: impl FnMut(&mut O, Option<&mut P>, f32),
) {
    let start = Instant::now();
    let frame = Duration::from_millis(1000 / fps);
    let mut last_frame = start - frame;
    println!("Overlay running. Press Ctrl+C to exit.");
    while overlay.poll_events() && second.as_mut().is_none_or(|p| p.poll_events()) {
        if last_frame.elapsed() >= frame {
            tick(&mut overlay, second.as_mut(), start.elapsed().as_secs_f32());
            overlay.render();
            if let Some(p) = second.as_mut() {
                p.render();
            }
            last_frame = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(if overlay.is_interactive() { 4 } else { 16 }));
    }
}

fn metric(players: u32) -> Result<(), baras_overlay::PlatformError> {
    let appearance = OverlayAppearanceConfig {
        bar_gradient: true,
        ..Default::default()
    };
    let mut overlay = MetricOverlay::new(
        window("baras-dps-metric", 280, 60 + 22 * players),
        "DPS Meter",
        appearance,
        true,
        false,
        1.0,
        ClassIconMode::Class,
        true,
        false,
        0.32,
    )?;
    let entries = (0..players)
        .map(|i| {
            let value = 15_000 - 800 * i as i64;
            MetricEntry {
                name: format!("Player {}", i + 1),
                value,
                max_value: 15_000,
                total_value: value * 180,
                color: colors::dps_bar_fill(),
                split_value: (i % 2 == 0).then_some(value * 7 / 10),
                total_split_value: (i % 2 == 0).then_some(value * 126),
                split_color: None,
                class_icon: None,
                role: None,
                discipline_icon: None,
                class_name: None,
                display_value: None,
                display_total: None,
                player: None,
                is_local: i == 0,
                is_enemy: false,
            }
        })
        .collect();
    overlay.set_entries(entries);
    run(overlay, 10, |overlay, elapsed| {
        let secs = elapsed as u64;
        overlay.set_title(&format!("DPS Meter - {}:{:02}", secs / 60, secs % 60));
    });
    Ok(())
}

fn raid() -> Result<(), baras_overlay::PlatformError> {
    let players = [
        (
            "Tanky McTank",
            PlayerRole::Tank,
            "juggernaut.png",
            Some(("Guard", [100, 150, 220])),
        ),
        (
            "Healz4Days",
            PlayerRole::Healer,
            "sorcerer.png",
            Some(("Resurgence", [100, 220, 100])),
        ),
        (
            "PewPewLazors",
            PlayerRole::Dps,
            "sniper.png",
            Some(("Kolto Probe", [150, 255, 150])),
        ),
        ("StabbySith", PlayerRole::Dps, "assassin.png", None),
        (
            "OffTankOT",
            PlayerRole::Tank,
            "powertech.png",
            Some(("Saber Ward", [255, 200, 100])),
        ),
        ("HoTsOnYou", PlayerRole::Healer, "operative.png", None),
        (
            "StandInFire",
            PlayerRole::Dps,
            "marauder.png",
            Some(("Burning", [255, 100, 50])),
        ),
    ];
    let mut frames: Vec<RaidFrame> = players
        .into_iter()
        .enumerate()
        .map(|(slot, (name, role, icon, effect))| RaidFrame {
            slot: slot as u8,
            player_id: Some(1001 + slot as i64),
            name: name.to_string(),
            hp_percent: 0.0,
            role,
            class_icon: Some(icon.to_string()),
            effects: effect
                .into_iter()
                .map(|(effect_name, [r, g, b])| {
                    RaidEffect::new(100 * (slot as u64 + 1), effect_name)
                        .with_color(tiny_skia::Color::from_rgba8(r, g, b, 255))
                })
                .collect(),
            is_self: slot == 0,
            ambiguous: false,
        })
        .collect();
    frames.push(RaidFrame::empty(7));

    let mut overlay = RaidOverlay::new(window("baras-raid", 220, 200), RaidOverlaySettings::default())?;
    overlay.set_frames(frames);
    overlay.set_interaction_mode(InteractionMode::Move);
    run(overlay, 60, |_, _| {});
    Ok(())
}

fn timers() -> Result<(), baras_overlay::PlatformError> {
    let config = TimerOverlayConfig {
        bar_gradient: true,
        ..Default::default()
    };
    let overlay = TimerOverlay::new(window("baras-timers", 240, 210), config, "Timers")?;
    let mechanics: [(&str, f32, [u8; 4]); 5] = [
        ("Doom", 30.0, [255, 180, 50, 255]),
        ("Lightning Storm", 20.0, [100, 150, 255, 255]),
        ("Adds Spawn", 20.0, [180, 100, 220, 255]),
        ("Enrage Check", 60.0, [255, 180, 50, 255]),
        ("A VERY LONG Tank Swap", 15.0, [100, 220, 100, 255]),
    ];
    // Adds Spawn: the boss model drops it with 8s left; its X shows for one GCD, then the slot clears
    const DROP_AT: f32 = 8.0;
    const X_SECS: f32 = 1.5;
    // Heave: a 12s bar with a 2-GCD window whose cast comes late; it holds at 0 labeled "~0",
    // and restarts when the cast lands 3.5s past its zero
    const HEAVE_SECS: f32 = 12.0;
    const HEAVE_LATE: f32 = 3.5;
    run(overlay, 10, |overlay, elapsed| {
        let mut entries = mechanics
            .iter()
            .filter_map(|&(name, cycle, color)| {
                let remaining = cycle - elapsed % cycle;
                let dropped = name == "Adds Spawn" && remaining <= DROP_AT;
                if dropped && remaining <= DROP_AT - X_SECS {
                    return None;
                }
                Some(TimerEntry {
                    key: 0,
                    name: name.to_string(),
                    // a dropped bar holds still where it was dropped
                    remaining_secs: if dropped { DROP_AT } else { remaining },
                    total_secs: cycle,
                    color,
                    icon_ability_id: None,
                    icon: None,
                    upcoming: false,
                    // model-driven look: a 3-GCD window on Doom
                    window_secs: if name == "Doom" { 4.5 } else { 0.0 },
                    dropped,
                    tie: 0,
                })
            })
            .collect::<Vec<_>>();
        let since_zero = elapsed % (HEAVE_SECS + HEAVE_LATE) - HEAVE_SECS;
        entries.push(TimerEntry {
            key: 0,
            name: "Heave".to_string(),
            remaining_secs: (-since_zero).max(0.0),
            total_secs: HEAVE_SECS,
            color: [60, 90, 200, 255],
            icon_ability_id: None,
            icon: None,
            upcoming: since_zero >= 0.0,
            window_secs: 3.0,
            dropped: false,
            tie: 0,
        });
        overlay.set_data(TimerData { entries });
    });
    Ok(())
}

/// The boss's priority board at `t`
fn board_data(
    board: &[baras_types::ReplayBoard],
    t: f32,
    icons: Option<&baras_overlay::icons::IconCache>,
) -> BossPriorityData {
    let Some(b) = board.iter().take_while(|b| b.t <= t).last() else {
        return BossPriorityData::default();
    };
    let ability = |a: &baras_types::BoardAbility| BossPriorityAbility {
        name: a.name.clone(),
        icon_ability_id: a.icon_ability_id,
        color: a.color,
        icon: icons.and_then(|c| c.get_icon(a.icon_ability_id)),
    };
    BossPriorityData {
        next_in: b.next.map(|p| p - t),
        since_cast: t - b.canceled_at.or(b.turn.as_ref().map(|turn| turn.1)).unwrap_or(0.0),
        canceled_ago: b.canceled_at.map(|c| t - c),
        hold_in: b.turn.as_ref().map_or(0.0, |turn| (turn.2 - t).max(0.0)),
        rows: b
            .rows
            .iter()
            .map(|r| BossPriorityRow {
                ability: ability(&r.ability),
                prio: r.prio,
                ready_in: r.off_cooldown.map(|at| (at - t).max(0.0)),
                free_in: r.free.map(|at| (at - t).max(0.0)),
                cooldown_secs: match (r.off_cooldown, r.last) {
                    (Some(at), Some(last)) => at - last,
                    _ => 0.0,
                },
            })
            .collect(),
    }
}

/// One pull of a log through the real timer replay, played back on the timers overlay.
/// args: <log> <definition.toml> <area_entered_line> <start_line> <end_line> <YYYY-MM-DD> [from_secs] [speed] [--queue]
fn replay(args: &[String]) -> Result<(), baras_overlay::PlatformError> {
    use baras_core::dsl::{LoadedBoss, load_bosses_from_file};
    use baras_core::timers::{ReplayLines, TimerPreferences, replay_timers};
    use baras_types::{ReplayTimer, ReplayTimerEnd, TimerDisplay};
    use std::path::Path;

    let show_queue = args.iter().any(|arg| arg == "--queue");
    let a: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();

    const X_SECS: f32 = 1.5;
    let date = chrono::NaiveDate::parse_from_str(a[5], "%Y-%m-%d")
        .expect("date is YYYY-MM-DD")
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let lines = ReplayLines {
        path: Path::new(&a[0]),
        session_date: date,
        area_entered: a[2].parse().ok(),
        start: a[3].parse().expect("start line"),
        end: a[4].parse().expect("end line"),
        fight_start: None,
        warm_from: None,
    };
    let bosses = load_bosses_from_file(Path::new(&a[1])).expect("definition parses");
    let bosses = LoadedBoss::for_file(bosses, Path::new(&a[1]));
    let out = replay_timers(
        lines,
        bosses,
        TimerPreferences::default(),
        TimerDisplay::default(),
        None,
    )
    .expect("pull replays");
    let from: f32 = a.get(6).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let speed: f32 = a.get(7).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let length = out.timers.iter().map(|t| t.stop).fold(0.0, f32::max);

    let config = TimerOverlayConfig {
        bar_gradient: true,
        ..Default::default()
    };
    let overlay = TimerOverlay::new(
        OverlayConfig {
            click_through: true, // locked, as in a fight: no move-mode frame
            ..window("baras-timers", 280, 330)
        },
        config,
        "Timers",
    )?;
    let queue_overlay = if show_queue {
        Some(BossPriorityOverlay::new(
            OverlayConfig {
                x: 600,
                click_through: true,
                ..window("baras-boss-priority", 240, 210)
            },
            Default::default(),
        )?)
    } else {
        None
    };
    let icons = baras_overlay::icons::IconCache::new(
        Path::new("assets/icons/icons.csv"),
        Path::new("assets/icons/icons.zip"),
        200,
    )
    .map_err(|e| println!("no icons: {e}"))
    .ok();
    println!("board snapshots: {}", out.board.len());
    // what the bar shows at `t`: seconds left, or None while hidden
    let left = |timer: &ReplayTimer, t: f32| {
        let left = (timer.end_at(t) - t).max(0.0);
        (timer.show_at_secs <= 0.0 || left <= timer.show_at_secs).then_some(left)
    };
    let mut last_second = -1;
    run_pair(overlay, queue_overlay, 20, |overlay, queue_overlay, elapsed| {
        let t = from + (elapsed * speed) % (length - from).max(1.0);
        if let Some(q) = queue_overlay {
            q.set_data(board_data(&out.board, t, icons.as_ref()));
        }
        if t as i32 != last_second {
            last_second = t as i32;
            println!("{}:{:02}", last_second / 60, last_second % 60);
        }
        let running = |timer: &&ReplayTimer| timer.start <= t && t < timer.stop;
        let entries = out
            .timers
            .iter()
            .enumerate()
            .filter_map(|(key, timer)| {
                // a dropped ability keeps an X in its slot for one GCD
                let dropped = timer.ended == ReplayTimerEnd::Removed && (timer.stop..timer.stop + X_SECS).contains(&t);
                let at = if dropped { timer.stop } else { t };
                if !dropped && !running(&timer) {
                    return None;
                }
                Some(TimerEntry {
                    key: key as u64,
                    name: timer.name.clone(),
                    remaining_secs: left(timer, at)?,
                    total_secs: if timer.show_at_secs > 0.0 {
                        timer.show_at_secs
                    } else {
                        timer.end_at(at) - timer.start
                    },
                    color: timer.color,
                    icon_ability_id: None,
                    icon: None,
                    upcoming: timer.model && at >= timer.end_at(at),
                    window_secs: timer.window_secs,
                    dropped,
                    tie: timer.tie_at(at),
                })
            })
            .collect();
        overlay.set_data(TimerData { entries });
    });
    Ok(())
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env().add_directive(tracing::Level::INFO.into()))
        .init();

    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str).unwrap_or("--metric") {
        "--metric" => metric(args.get(2).and_then(|n| n.parse().ok()).unwrap_or(4)),
        "--raid" => raid(),
        "--timers" => timers(),
        "--replay" if args.len() >= 8 => replay(&args[2..]),
        _ => {
            println!(
                "Usage: cargo run -p baras-overlay --example demo -- [--metric [N] | --raid | --timers | --replay <log> <definition> <area line> <start line> <end line> <date> [from secs] [speed] [--queue]]"
            );
            Ok(())
        }
    };
    if let Err(e) = result {
        tracing::error!(error = %e, "Failed to create overlay");
    }
}
