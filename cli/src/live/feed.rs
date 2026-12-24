use std::collections::HashSet;
use std::time::{Duration, Instant};

use baras_core::engine::{Cue, CueKind};
use baras_core::output::{LiveEffect, LiveFight, LiveMessage, SignalConverter};
use baras_core::timers::TimerBar;
use baras_core::{Engine, GameSignal, Step};

use super::Part;
use super::messages::{EffectEnd, live_cue, live_fight, live_timer, shown_effects, shown_timers};

/// Its numbers change with every hit
const FIGHT_EVERY: Duration = Duration::from_millis(500);

/// Remembers what was sent, so the fight, timers and effects go out only when they change
pub struct Feed {
    parts: Vec<Part>,
    converter: SignalConverter,
    fight: Option<Option<LiveFight>>,
    fight_at: Option<Instant>,
    timers: Option<Vec<TimerBar>>,
    effects: Option<Vec<(LiveEffect, EffectEnd)>>,
    /// Alerts that count down come again on every tick
    counting: HashSet<String>,
}

impl Feed {
    pub fn new(parts: &[Part]) -> Self {
        Self {
            parts: parts.to_vec(),
            converter: SignalConverter::default(),
            fight: None,
            fight_at: None,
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
        let Some(now) = engine.now().filter(|_| self.sends(Part::Signals)) else {
            return;
        };
        let (timestamp, cache) = (now.naive(), engine.cache());
        let mut known = Vec::new();
        if cache.player_initialized {
            known.push(GameSignal::PlayerInitialized {
                entity_id: cache.player.id,
                name: cache.player.name,
                timestamp,
            });
        }
        let area = &cache.current_area;
        if area.area_id != 0 {
            known.push(GameSignal::AreaEntered {
                area_id: area.area_id,
                area_name: area.area_name.clone(),
                difficulty_id: area.difficulty_id,
                difficulty_name: area.difficulty_name.clone(),
                timestamp,
            });
        }
        let mut players: Vec<_> = cache
            .player_disciplines
            .values()
            .filter(|player| player.discipline_id != 0)
            .collect();
        players.sort_unstable_by_key(|player| player.id);
        known.extend(players.into_iter().map(|player| GameSignal::DisciplineChanged {
            entity_id: player.id,
            class_id: player.class_id,
            discipline_id: player.discipline_id,
            timestamp,
        }));
        self.convert(&known, out);
    }

    pub fn signals(&mut self, steps: &[Step], out: &mut Vec<LiveMessage>) {
        if !self.sends(Part::Signals) {
            return;
        }
        for step in steps {
            for before in &step.before {
                self.convert(&before.signals, out);
            }
            self.convert(&step.signals, out);
        }
    }

    fn convert(&mut self, signals: &[GameSignal], out: &mut Vec<LiveMessage>) {
        out.extend(
            signals
                .iter()
                .filter_map(|signal| self.converter.convert(signal))
                .map(|signal| LiveMessage::Signal { signal }),
        );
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

    pub fn changes(&mut self, engine: &Engine, at: Instant, out: &mut Vec<LiveMessage>) {
        if self.sends(Part::Fights) {
            self.fight(engine, at, out);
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
                        .map(|(effect, end)| LiveEffect {
                            remaining_secs: end.remaining(engine),
                            ..effect.clone()
                        })
                        .collect(),
                });
                self.effects = Some(effects);
            }
        }
    }

    /// At once when it starts, ends or changes its boss or phase, else now and then
    fn fight(&mut self, engine: &Engine, at: Instant, out: &mut Vec<LiveMessage>) {
        let same = match (&self.fight, engine.fight()) {
            (Some(None), None) => true,
            (Some(Some(sent)), Some(now)) => {
                sent.encounter_id == now.encounter_id()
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
        let fight = engine.fight().map(|fight| live_fight(engine, &fight));
        if self.fight.as_ref() != Some(&fight) {
            out.push(LiveMessage::Fight { fight: fight.clone() });
            self.fight = Some(fight);
        }
    }
}
