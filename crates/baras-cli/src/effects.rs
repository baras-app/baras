use jiff::SignedDuration;
use std::collections::{HashMap, HashSet};

use baras_engine::effects::{EffectState, EffectView};
use baras_engine::{Engine, GameTime, TimerScope};
use baras_types::DisplayTarget;

use clap::Args;

use crate::PlayerArgs;
use crate::definitions::Definitions;
use crate::error::CliError;
use crate::fights::{self, FightArgs};
use crate::live::messages::NewCues;
use crate::output::{EffectCue, EffectEnd, EffectRun, FightEffects, StackChange};

#[derive(Args)]
pub struct EffectsArgs {
    #[command(flatten)]
    fight: FightArgs,
    #[command(flatten)]
    player: PlayerArgs,
}

/// As often as `live` looks
const TICK: SignedDuration = SignedDuration::from_millis(100);

/// The log up to the end of the fight through the effect tracker, as if it were being written
pub fn run(EffectsArgs { fight: args, player }: &EffectsArgs) -> Result<(), CliError> {
    let definitions = Definitions::load(&args.log)?;
    let found = fights::read(&args.path, &args.log, &definitions)?;
    let fight = fights::find(&found, &args.path, args.fight)?;
    let duration_secs = fight.duration_ms as f32 / 1000.0;

    // This scope leaves the timers out: bosses and phases are all the effects need
    let encounters = definitions.encounters()?.with_scope(TimerScope::ForPhases);
    let mut engine = Engine::new()
        .with_encounters(encounters)
        .with_effects(definitions.effects()?)
        .with_settings(player.settings(&definitions)?);
    let mut recorder = Recorder {
        fight_start: fight.started_at,
        open: HashMap::new(),
        met: HashMap::new(),
        done: Vec::new(),
    };
    let mut new_cues = NewCues::default();
    let mut cues = Vec::new();
    // One that was on before the fight is met at its first moment, with the start it had
    let mut look = |engine: &mut Engine, now: GameTime| {
        let secs = now.secs_since(recorder.fight_start);
        let due = new_cues.of(engine.take_cues());
        if (0.0..=duration_secs).contains(&secs) {
            recorder.look(engine, secs);
            cues.extend(due.into_iter().map(|cue| EffectCue { at_secs: secs, cue }));
        }
        secs <= duration_secs
    };
    let mut events = fights::open(&args.path, &args.log)?.events()?.peekable();
    let mut last: Option<GameTime> = None;
    'log: while let Some(event) = events.next() {
        let event = event?;
        let now = event.timestamp;
        // Effects run out between two lines too
        while let Some(due) = last.map(|last| last + TICK).filter(|due| *due < now) {
            engine.tick(due);
            last = Some(due);
            if !look(&mut engine, due) {
                break 'log;
            }
        }
        for line in engine.entry_lines(&event).into_iter().flatten() {
            engine.push_live(line, now);
        }
        engine.push_live(event, now);
        // The game writes the lines of one moment together
        if matches!(events.peek(), Some(Ok(next)) if next.timestamp == now) {
            continue;
        }
        engine.tick(now);
        last = last.max(Some(now));
        if !look(&mut engine, now) {
            break;
        }
    }
    cues.sort_by(|a, b| {
        (a.at_secs.total_cmp(&b.at_secs)).then_with(|| (&a.cue.id, &a.cue.text).cmp(&(&b.cue.id, &b.cue.text)))
    });
    fights::print_json(&FightEffects {
        fight: fight.into(),
        effects: recorder.finish(),
        cues,
    })
}

/// Definition id, source id, target id
type Key = (String, i64, i64);

struct Open {
    run: EffectRun,
    ends_at: Option<GameTime>,
    stacks: u8,
}

struct Recorder {
    fight_start: GameTime,
    open: HashMap<Key, Open>,
    /// Definition id and source id → the start of the last one, and when it was first seen
    met: HashMap<(String, i64), (GameTime, f32)>,
    done: Vec<EffectRun>,
}

impl Recorder {
    fn look(&mut self, engine: &Engine, at_secs: f32) {
        let mut seen = HashSet::new();
        let shown = engine
            .effects()
            .filter(|view| view.display_targets.iter().any(|target| *target != DisplayTarget::None));
        for view in shown {
            let key = (view.id.to_owned(), view.source.id, view.target.id);
            seen.insert(key.clone());
            // A cooldown used again while it showed as ready
            let used_again = |open: &Open| open.run.ready_secs.is_some() && view.state == EffectState::Active;
            if self.open.get(&key).is_some_and(used_again) {
                self.close(&key, at_secs);
            }
            match self.open.get_mut(&key) {
                Some(open) => open.changed(&view, at_secs, self.fight_start),
                None => {
                    let start_secs = self.start_of(&view, at_secs);
                    self.open.insert(key, Open::new(&view, start_secs));
                }
            }
        }
        let gone: Vec<Key> = self.open.keys().filter(|key| !seen.contains(*key)).cloned().collect();
        for key in gone {
            self.close(&key, at_secs);
        }
    }

    /// One that starts over, also on someone else, keeps the moment of its first start
    fn start_of(&mut self, view: &EffectView, at_secs: f32) -> f32 {
        let met = self.met.entry((view.id.to_owned(), view.source.id));
        let met = met.or_insert((view.started_at, at_secs));
        if met.0 != view.started_at {
            *met = (view.started_at, at_secs);
        }
        match met.1 < at_secs {
            true => at_secs,
            false => view.started_at.secs_since(self.fight_start),
        }
    }

    fn close(&mut self, key: &Key, at_secs: f32) {
        let Some(open) = self.open.remove(key) else {
            return;
        };
        let due = open.ends_at.map(|end| end.secs_since(self.fight_start));
        let (end_secs, ended) = match due {
            Some(due) if due <= at_secs => (due, EffectEnd::RanOut),
            _ => (at_secs, EffectEnd::Removed),
        };
        self.done.push(EffectRun {
            end_secs: Some(end_secs),
            ended: Some(ended),
            ..open.run
        });
    }

    /// By start. Those still open were on when the fight ended
    fn finish(mut self) -> Vec<EffectRun> {
        self.done.extend(self.open.into_values().map(|open| open.run));
        self.done.sort_by(|a, b| {
            (a.start_secs.total_cmp(&b.start_secs))
                .then_with(|| (&a.id, a.source.id, a.target.id).cmp(&(&b.id, b.source.id, b.target.id)))
        });
        self.done
    }
}

impl Open {
    fn new(view: &EffectView, start_secs: f32) -> Self {
        let run = EffectRun {
            id: view.id.to_owned(),
            name: view.name.to_owned(),
            source: view.source.into(),
            target: view.target.into(),
            is_mine: view.is_mine,
            display_targets: view
                .display_targets
                .iter()
                .copied()
                .filter(|target| *target != DisplayTarget::None)
                .collect(),
            start_secs,
            end_secs: None,
            ended: None,
            total_secs: view.total_secs,
            stacks: view.stacks,
            stack_changes: Vec::new(),
            refreshed_secs: Vec::new(),
            ready_secs: None,
        };
        Self {
            run,
            ends_at: view.ends_at,
            stacks: view.stacks,
        }
    }

    fn changed(&mut self, view: &EffectView, at_secs: f32, fight_start: GameTime) {
        if view.stacks != self.stacks {
            self.stacks = view.stacks;
            self.run.stack_changes.push(StackChange {
                at_secs,
                stacks: view.stacks,
            });
        }
        if view.state == EffectState::Ready {
            // It came up between two looks
            let due = self.ends_at.map(|end| end.secs_since(fight_start));
            self.run
                .ready_secs
                .get_or_insert(due.map_or(at_secs, |due| due.min(at_secs)));
        } else if view.ends_at != self.ends_at {
            self.ends_at = view.ends_at;
            self.run.total_secs = view.total_secs;
            self.run.refreshed_secs.push(at_secs);
        }
    }
}
