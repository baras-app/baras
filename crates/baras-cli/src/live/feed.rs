use std::collections::HashSet;
use std::time::{Duration, Instant};

use chrono::{SecondsFormat, Utc};

use crate::output::{FightReport, LiveEffect, LiveFight, LiveMessage, LiveRun, LiveState, SignalConverter};
use baras_engine::timers::TimerBar;
use baras_engine::{Cue, CueKind, Engine, Name, Signal, Step};

use super::Part;
use super::messages::{EffectEnd, live_cue, live_timer, shown_effects, shown_timers};

fn with_remaining(effect: &LiveEffect, end: EffectEnd, engine: &Engine) -> LiveEffect {
    LiveEffect {
        remaining_secs: end.remaining(engine),
        ..effect.clone()
    }
}

/// Its numbers change with every hit
const FIGHT_EVERY: Duration = Duration::from_millis(500);

/// A reader who counts on from the last message may be off by this much, on their own clock
const RUN_DRIFT_SECS: f32 = 1.5;

/// Remembers what was sent, so the fight, timers and effects go out only when they change
pub struct Feed {
    parts: Vec<Part>,
    /// Of a replay
    speed: f32,
    converter: SignalConverter,
    fight: Option<Option<LiveFight>>,
    fight_at: Option<Instant>,
    run: Option<(Option<LiveRun>, Instant)>,
    timers: Option<Vec<TimerBar>>,
    effects: Option<Vec<(LiveEffect, EffectEnd)>>,
    /// Alerts that count down come again on every tick
    counting: HashSet<String>,
}

impl Feed {
    pub fn new(parts: &[Part], speed: f32) -> Self {
        Self {
            parts: parts.to_vec(),
            speed,
            converter: SignalConverter::default(),
            fight: None,
            fight_at: None,
            run: None,
            timers: None,
            effects: None,
            counting: HashSet::new(),
        }
    }

    fn sends(&self, part: Part) -> bool {
        self.parts.contains(&part)
    }

    /// For lines read before anyone listened: who logs, where, and the disciplines known
    pub fn where_it_stands(&mut self, engine: &Engine, out: &mut Vec<LiveMessage>) {
        let Some(timestamp) = engine.now().filter(|_| self.sends(Part::Signals)) else {
            return;
        };
        let mut known = Vec::new();
        if let Some(player) = engine.player().filter(|_| engine.player_confirmed()) {
            known.push(Signal::PlayerInitialized {
                entity_id: player.id,
                name: Name::new(player.name),
                timestamp,
            });
        }
        if let Some(area) = engine.area() {
            known.push(Signal::AreaEntered {
                area_id: area.id,
                area_name: area.name.to_string(),
                difficulty_id: area.difficulty_id,
                difficulty_name: area.difficulty_name.to_string(),
                timestamp,
            });
        }
        let players = engine.known_players().into_iter();
        known.extend(
            players
                .filter(|player| player.discipline_id != 0)
                .map(|player| Signal::DisciplineChanged {
                    entity_id: player.id,
                    class_id: player.class_id,
                    discipline_id: player.discipline_id,
                    timestamp,
                }),
        );
        for signal in &known {
            self.signal(signal, out);
        }
    }

    /// The signals, and the result of a fight right after the one that ends it
    pub fn steps(&mut self, engine: &Engine, steps: &[Step], out: &mut Vec<LiveMessage>) {
        for signal in steps.iter().flat_map(|step| &step.signals) {
            if self.sends(Part::Signals) {
                self.signal(signal, out);
            }
            if let Signal::CombatEnded { fight_id, .. } = signal
                && self.sends(Part::Fights)
                && let Some(fight) = engine.finished_fight(*fight_id)
            {
                out.push(LiveMessage::FightEnded {
                    fight: FightReport::new(fight, None),
                });
            }
        }
    }

    fn signal(&mut self, signal: &Signal, out: &mut Vec<LiveMessage>) {
        let signal = self.converter.convert(signal);
        out.extend(signal.map(|signal| LiveMessage::Signal { signal }));
    }

    pub fn cues(&mut self, cues: Vec<Cue>, out: &mut Vec<LiveMessage>) {
        if !self.sends(Part::Cues) {
            return;
        }
        let mut counting = HashSet::new();
        for cue in cues {
            if let CueKind::Text(alert) = &cue.kind
                && alert.remaining_secs.is_some()
            {
                let again = self.counting.contains(&cue.id) || counting.contains(&cue.id);
                counting.insert(cue.id.clone());
                if again {
                    continue;
                }
            }
            out.push(LiveMessage::Cue { cue: live_cue(cue) });
        }
        self.counting = counting;
    }

    /// All of it as it is now, whatever was sent
    pub fn state(&self, engine: &Engine, log: Option<LiveMessage>, catching_up: bool) -> LiveState {
        let has = |part| self.sends(part) && !catching_up;
        let fight = engine.fight().filter(|_| has(Part::Fights));
        let timers = if has(Part::Encounters) {
            shown_timers(engine)
        } else {
            Vec::new()
        };
        let effects = if has(Part::Effects) {
            shown_effects(engine)
        } else {
            Vec::new()
        };
        LiveState {
            sent_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            log,
            catching_up,
            fight: fight.as_ref().map(LiveFight::new),
            run: LiveRun::new(engine).filter(|_| has(Part::Fights)),
            last_fight: engine
                .fights()
                .last()
                .filter(|_| has(Part::Fights))
                .map(|fight| FightReport::new(fight, None)),
            timers: timers.iter().map(|bar| live_timer(engine, bar)).collect(),
            effects: effects
                .iter()
                .map(|(effect, end)| with_remaining(effect, *end, engine))
                .collect(),
        }
    }

    pub fn changes(&mut self, engine: &Engine, at: Instant, out: &mut Vec<LiveMessage>) {
        if self.sends(Part::Fights) {
            self.fight(engine, at, out);
            self.run(engine, at, out);
        }
        if self.sends(Part::Encounters) {
            let timers = shown_timers(engine);
            if self.timers.as_ref() != Some(&timers) {
                out.push(LiveMessage::Timers {
                    timers: timers.iter().map(|bar| live_timer(engine, bar)).collect(),
                });
                self.timers = Some(timers);
            }
        }
        if self.sends(Part::Effects) {
            let effects = shown_effects(engine);
            if self.effects.as_ref() != Some(&effects) {
                out.push(LiveMessage::Effects {
                    effects: effects
                        .iter()
                        .map(|(effect, end)| with_remaining(effect, *end, engine))
                        .collect(),
                });
                self.effects = Some(effects);
            }
        }
    }

    /// Not while it only counts on
    fn run(&mut self, engine: &Engine, at: Instant, out: &mut Vec<LiveMessage>) {
        let run = LiveRun::new(engine);
        let same = match (&self.run, &run) {
            (Some((None, _)), None) => true,
            (Some((Some(sent), sent_at)), Some(now)) => {
                let counted = match sent.running {
                    true => at.saturating_duration_since(*sent_at).as_secs_f32() * self.speed,
                    false => 0.0,
                };
                let as_sent = LiveRun {
                    elapsed_secs: sent.elapsed_secs,
                    ..now.clone()
                };
                let drift = (sent.elapsed_secs + counted - now.elapsed_secs).abs();
                *sent == as_sent && drift < RUN_DRIFT_SECS * self.speed.max(1.0)
            }
            _ => false,
        };
        if !same {
            out.push(LiveMessage::Run { run: run.clone() });
            self.run = Some((run, at));
        }
    }

    /// At once when it starts, ends or changes its boss or phase, else now and then
    fn fight(&mut self, engine: &Engine, at: Instant, out: &mut Vec<LiveMessage>) {
        let same = match (&self.fight, engine.fight()) {
            (Some(None), None) => true,
            (Some(Some(sent)), Some(now)) => {
                sent.fight_id == now.fight_id()
                    && sent.boss_id.as_deref() == now.boss().map(|boss| boss.id.as_str())
                    && sent.phase.as_deref() == now.phase()
            }
            _ => false,
        };
        let recent = self
            .fight_at
            .is_some_and(|last| at.saturating_duration_since(last) < FIGHT_EVERY);
        if same && recent {
            return;
        }
        self.fight_at = Some(at);
        let fight = engine.fight().as_ref().map(LiveFight::new);
        if self.fight.as_ref() != Some(&fight) {
            out.push(LiveMessage::Fight { fight: fight.clone() });
            self.fight = Some(fight);
        }
    }
}
