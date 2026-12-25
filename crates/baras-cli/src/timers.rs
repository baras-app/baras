use baras_engine::log::log_started_at;
use baras_engine::timer_replay::{ReplayLines, replay_timers};
use baras_engine::timers::TimerPreferences;
use baras_types::{ReplayTimerEnd, ReplayTimers, TimerDisplay};

use crate::definitions::Definitions;
use crate::error::CliError;
use crate::fights::{self, FightArgs};
use crate::output::{FightHeader, FightTimers, StateChange, TimerAlert, TimerCue, TimerEnd, TimerMove, TimerRun};

/// The fight through the timers of its area, as the app's Replay tab runs them
pub fn run(args: &FightArgs) -> Result<(), CliError> {
    let definitions = Definitions::load(&args.log)?;
    let engine = fights::read(&args.path, &args.log, &definitions)?;
    let fight = fights::find(&engine, &args.path, args.fight)?;
    let no_timers = |why| CliError::NoTimers { fight: args.fight, why };

    let (Some(_), Some(start), Some(end)) = (&fight.boss_name, fight.event_start_line, fight.event_end_line) else {
        return Err(no_timers("it is no boss fight"));
    };
    let mut bosses = definitions
        .bosses(fight.area_id)?
        .ok_or_else(|| no_timers("its area has no definitions"))?;
    // So that every sound's time is recorded
    for timer in bosses.iter_mut().flat_map(|boss| &mut boss.def.timers) {
        timer.audio.enabled = true;
    }
    let lines = ReplayLines {
        path: &args.path,
        session_date: log_started_at(&args.path, args.log.date)?,
        area_entered: fight.area_entered_line,
        start,
        end,
        fight_start: Some(fight.started_at.whole_second()),
        warm_from: None,
        hide_names: args.log.hide_names(),
    };
    let display = TimerDisplay {
        smooth_model_bars: true,
        ..TimerDisplay::default()
    };
    let player = engine.player().map(|player| player.id);
    let replay = replay_timers(lines, bosses, TimerPreferences::default(), display, player)?
        .ok_or_else(|| no_timers("read alone, its lines start another fight"))?;
    fights::print_json(&report(fight.into(), replay))
}

/// In an order that is the same on every run: things of one moment come out of hash maps
fn report(fight: FightHeader, replay: ReplayTimers) -> FightTimers {
    let mut timers: Vec<_> = replay
        .timers
        .into_iter()
        .map(|timer| TimerRun {
            id: timer.id,
            name: timer.name,
            start_secs: timer.start,
            end_secs: timer.end,
            stop_secs: timer.stop,
            ended: match timer.ended {
                ReplayTimerEnd::Expired => TimerEnd::Expired,
                ReplayTimerEnd::Canceled => TimerEnd::Canceled,
                ReplayTimerEnd::Restarted => TimerEnd::Restarted,
                ReplayTimerEnd::Removed => TimerEnd::Removed,
            },
            show_at_secs: timer.show_at_secs,
            dynamic: timer.model,
            moves: timer
                .moves
                .into_iter()
                .map(|(at_secs, end_secs)| TimerMove { at_secs, end_secs })
                .collect(),
        })
        .collect();
    timers.sort_by(|a, b| {
        (a.start_secs.total_cmp(&b.start_secs))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.stop_secs.total_cmp(&b.stop_secs))
    });
    let mut alerts: Vec<_> = replay
        .alerts
        .into_iter()
        .map(|alert| TimerAlert {
            at_secs: alert.t,
            id: alert.id,
            text: alert.text,
        })
        .collect();
    alerts.sort_by(|a, b| (a.at_secs.total_cmp(&b.at_secs)).then_with(|| (&a.id, &a.text).cmp(&(&b.id, &b.text))));
    let mut cues: Vec<_> = replay
        .cues
        .into_iter()
        .map(|cue| TimerCue {
            at_secs: cue.t,
            id: cue.id,
        })
        .collect();
    cues.sort_by(|a, b| a.at_secs.total_cmp(&b.at_secs).then_with(|| a.id.cmp(&b.id)));
    // Changes to one counter keep their order
    let mut state = replay.state;
    state.sort_by(|a, b| {
        a.t.total_cmp(&b.t)
            .then_with(|| (a.counter, &a.id).cmp(&(b.counter, &b.id)))
    });
    let changes = state
        .into_iter()
        .map(|change| match change.counter {
            true => StateChange::Counter {
                at_secs: change.t,
                id: change.id,
                value: change.value,
            },
            false => StateChange::Phase {
                at_secs: change.t,
                id: change.id,
            },
        })
        .collect();
    FightTimers {
        fight,
        timers,
        alerts,
        cues,
        changes,
    }
}
