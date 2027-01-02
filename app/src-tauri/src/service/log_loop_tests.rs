//! The app and `baras_engine::live` (behind `baras-cli live`) each have their own loop around the engine. Both follow one
//! growing log here and have to say and count the same.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use baras_engine::live::Live;
use baras_engine::log::{line_time, lines};
use baras_engine::{Cue, CueKind, Effects, Encounters};
use baras_types::AppConfig;

use super::*;
use crate::audio::{AudioEvent, create_audio_channel};
use crate::mailbox::mailbox;
use crate::service::OverlayUpdate;
use crate::state::SharedState;

/// Long enough for the last fight's grace window
const AFTER_THE_LAST_LINE: Duration = Duration::from_secs(60);

fn heard(cues: Vec<Cue>) -> Vec<String> {
    let (texts, sounds): (Vec<Cue>, Vec<Cue>) = cues.into_iter().partition(|cue| matches!(cue.kind, CueKind::Text(_)));
    let (numbers, others): (Vec<Cue>, Vec<Cue>) = sounds
        .into_iter()
        .partition(|cue| matches!(cue.kind, CueKind::Countdown { .. }));
    let texts = texts.iter().map(|cue| format!("{cue:?}"));
    let sounds = numbers.iter().chain(&others).filter_map(AudioEvent::of);
    texts.chain(sounds.map(|event| format!("{event:?}"))).collect()
}

/// `opened_after`: how much of the log is there already
async fn play(log: &str, opened_after: Duration) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(log) = std::fs::read(root.join("test-log-files/operations").join(log)) else {
        eprintln!("Skipping: no {log} in test-log-files/operations");
        return;
    };
    // When each line is written, and where it ends
    let mut written = Vec::new();
    let (mut first, mut end) = (None, 0);
    for line in lines(&log) {
        end += line.len();
        let Some(time) = line_time(line) else { continue };
        let since = time.duration_since(*first.get_or_insert(time)).as_millis();
        written.push((Duration::from_millis(since.rem_euclid(24 * 60 * 60 * 1000) as u64), end));
    }
    let there_after = |time: Duration| match written.partition_point(|(at, _)| *at <= time) {
        0 => 0,
        n => written[n - 1].1,
    };

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("combat_2026-01-26_20_00_00_000000.txt");
    let mut game = File::create(&path).unwrap();
    let mut there = there_after(opened_after);
    game.write_all(&log[..there]).unwrap();

    let definitions = root.join("definitions");
    let encounters = Encounters::from_folder(definitions.join("encounters"))
        .unwrap()
        .with_all_sounds();
    let effects = Effects::from_folder(definitions.join("effects")).unwrap();
    let opened = Instant::now();

    let mut cli = Live::file(&path)
        .with_encounters(encounters.clone())
        .with_effects(effects.clone())
        .start_with(opened, |_, _| {})
        .unwrap();

    let engine = Engine::new().with_encounters(encounters).with_effects(effects);
    let (overlay_tx, mut overlay_rx) = mailbox::<OverlayUpdate>("overlay", 100_000);
    let (trigger_tx, _trigger_rx) = mpsc::channel(8);
    let (session_event_tx, _session_event_rx) = mpsc::unbounded_channel();
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let (writer_tx, _writer_rx) = mpsc::unbounded_channel();
    let (audio_tx, mut audio_rx) = create_audio_channel();
    let shared = Arc::new(SharedState::new(AppConfig::default()));
    let signals = AppSignals::new(shared.clone(), &engine, None, &mut Vec::new());
    let session = LiveSession::new(path.clone(), PathBuf::from(folder.path()), engine, true);
    let session = Arc::new(RwLock::new(session));
    let outbox = Outbox {
        shared,
        trigger_tx,
        session_event_tx,
        overlay_tx,
        cmd_tx,
    };
    let mut app = LogLoop::new(
        session.clone(),
        Follower::open(&path, None, None).unwrap(),
        signals,
        outbox,
    );
    app.catch_up(opened, true, None, Vec::new()).await;

    let mut said = 0;
    let mut time = opened_after;
    let over = written.last().unwrap().0 + AFTER_THE_LAST_LINE;
    for round in 0_u32.. {
        if time > over {
            break;
        }
        // The game writes in bursts, and not always whole lines
        let is_holding = round % 500 < 100;
        let to = there_after(time).saturating_sub(round as usize % 3 * 20);
        if to > there && (!is_holding || time > written.last().unwrap().0) {
            game.write_all(&log[there..to]).unwrap();
            there = to;
        }

        let at = opened + (time - opened_after);
        app.go_on(at, &audio_tx, &writer_tx).await;
        let mut by_app = Vec::new();
        while let Some(update) = overlay_rx.try_recv() {
            if let OverlayUpdate::AlertsFired(texts) = update {
                by_app.extend(texts.iter().map(|cue| format!("{cue:?}")));
            }
        }
        while let Ok(event) = audio_rx.try_recv() {
            by_app.push(format!("{event:?}"));
        }
        cli.update_with(at, |_, _| {}).unwrap();
        let by_cli = heard(cli.take_cues());
        assert_eq!(by_app, by_cli, "{:.2} s into the log", time.as_secs_f32());
        said += by_cli.len();
        time += ROUND;
    }

    assert_eq!(there, log.len(), "the whole log was written");
    let by_app = serde_json::to_value(session.read().await.fights()).unwrap();
    let by_cli = serde_json::to_value(cli.engine().fights()).unwrap();
    assert_eq!(by_app, by_cli);
    println!("{said} cues, {} fights", by_cli.as_array().unwrap().len());
    assert!(said > 0 && by_cli != serde_json::json!([]));
}

#[tokio::test]
#[ignore = "needs local logs"]
async fn a_boss_fight_is_the_same_for_the_app_and_the_cli() {
    play("nim_df_nefra.txt", Duration::ZERO).await;
}

#[tokio::test]
#[ignore = "needs local logs"]
async fn a_boss_and_trash_are_the_same_for_the_app_and_the_cli() {
    play("hm_tos_malaphar.txt", Duration::ZERO).await;
}

/// Neither says anything of the lines from before
#[tokio::test]
#[ignore = "needs local logs"]
async fn a_fight_joined_in_the_middle_is_the_same_for_the_app_and_the_cli() {
    // The pull is 3:51 into the log
    play("nim_df_nefra.txt", Duration::from_secs(4 * 60 + 40)).await;
}
