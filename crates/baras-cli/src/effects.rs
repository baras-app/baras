use std::collections::{HashMap, HashSet};

use baras_engine::effects::tracker::{EffectState, EffectView, ViewEntity};
use baras_engine::{Engine, GameTime, TimerScope};
use baras_types::DisplayTarget;

use crate::definitions::Definitions;
use crate::error::CliError;
use crate::output::{EffectEnd, EffectRun, EntityRef, PullEffects, StackChange};
use crate::pulls::{self, PullArgs};

/// The log up to the end of the pull through the effect tracker, as if it were being written
pub fn run(args: &PullArgs) -> Result<(), CliError> {
    let definitions = Definitions::load(&args.log)?;
    let found = pulls::read(&args.path, &args.log, &definitions)?;
    let fight = pulls::find(&found, &args.path, args.pull)?;
    let duration_secs = fight.duration_ms as f32 / 1000.0;

    // This scope leaves the timers out: bosses and phases are all the effects need
    let encounters = definitions.encounters()?.scope(TimerScope::ForPhases);
    let mut engine = Engine::new()
        .with_encounters(encounters)
        .with_effects(definitions.effects()?);
    let mut recorder = Recorder {
        fight_start: fight.started_at,
        open: HashMap::new(),
        done: Vec::new(),
    };
    let mut events = pulls::open(&args.path, &args.log)?.events()?.peekable();
    while let Some(event) = events.next() {
        let event = event?;
        let at = event.timestamp;
        let now = GameTime::from_log(at);
        for line in engine.entry_lines(&event).into_iter().flatten() {
            engine.push_live(line, now);
        }
        engine.push_live(event, now);
        // The game writes the lines of one moment together
        if matches!(events.peek(), Some(Ok(next)) if next.timestamp == at) {
            continue;
        }
        engine.tick(now);
        let secs = now.secs_since(recorder.fight_start);
        if secs > duration_secs {
            break;
        }
        // One that was on before the fight is met at its first moment, with the start it had
        if secs >= 0.0 {
            recorder.look(&engine, secs);
        }
    }
    pulls::print_json(&PullEffects {
        pull: fight.into(),
        effects: recorder.finish(),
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
                Some(open) => open.changed(&view, at_secs),
                None => {
                    self.open.insert(key, Open::new(&view, self.fight_start));
                }
            }
        }
        let gone: Vec<Key> = self.open.keys().filter(|key| !seen.contains(*key)).cloned().collect();
        for key in gone {
            self.close(&key, at_secs);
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
    fn new(view: &EffectView, fight_start: GameTime) -> Self {
        let run = EffectRun {
            id: view.id.to_owned(),
            name: view.name.to_owned(),
            source: entity(view.source),
            target: entity(view.target),
            is_mine: view.is_mine,
            display_targets: view
                .display_targets
                .iter()
                .copied()
                .filter(|target| *target != DisplayTarget::None)
                .collect(),
            start_secs: view.started_at.secs_since(fight_start),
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

    fn changed(&mut self, view: &EffectView, at_secs: f32) {
        if view.stacks != self.stacks {
            self.stacks = view.stacks;
            self.run.stack_changes.push(StackChange {
                at_secs,
                stacks: view.stacks,
            });
        }
        if view.state == EffectState::Ready {
            self.run.ready_secs.get_or_insert(at_secs);
        } else if view.ends_at != self.ends_at {
            self.ends_at = view.ends_at;
            self.run.total_secs = view.total_secs;
            self.run.refreshed_secs.push(at_secs);
        }
    }
}

fn entity(entity: ViewEntity) -> EntityRef {
    EntityRef {
        id: entity.id,
        name: entity.name().to_owned(),
    }
}
