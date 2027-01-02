use std::collections::HashSet;

use crate::output::{BarState, CueAction, CueSource, EntityRef, LiveCue, LiveEffect, LiveTimer};
use baras_engine::effects::EffectState;
use baras_engine::timers::{self, TimerBar};
use baras_engine::{Cue, CueKind, Engine, GameTime};
use baras_types::DisplayTarget;

// ═══════════════════════════════════════════════════════════════════════════
// Timers
// ═══════════════════════════════════════════════════════════════════════════

/// Soonest first. Timers that only sound are left out: their cues are sent
pub fn shown_timers(engine: &Engine) -> Vec<TimerBar> {
    let Some(now) = engine.now() else {
        return Vec::new();
    };
    let mut bars = engine.boss_timers();
    bars.retain(|bar| bar.is_visible(now));
    bars.sort_by(|a, b| (a.ends_at, &a.id, a.instance).cmp(&(b.ends_at, &b.id, b.instance)));
    bars
}

pub fn live_timer(engine: &Engine, bar: &TimerBar) -> LiveTimer {
    LiveTimer {
        id: bar.id.clone(),
        name: bar.name.clone(),
        target: bar.instance.map(|id| EntityRef {
            id,
            name: engine.entity_name(id).unwrap_or_default().to_string(),
        }),
        state: match bar.state {
            timers::BarState::Running => BarState::Running,
            timers::BarState::Held => BarState::Held,
            timers::BarState::Canceled { .. } => BarState::Canceled,
        },
        remaining_secs: engine.now().map_or(0.0, |now| bar.remaining(now)),
        total_secs: bar.total_secs(),
        color: bar.color,
        icon_ability_id: bar.icon_ability_id,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Effects
// ═══════════════════════════════════════════════════════════════════════════

/// Kept beside the message, which has the seconds left instead and would never be the same twice
#[derive(Clone, Copy, PartialEq)]
pub struct EffectEnd(Option<GameTime>);

impl EffectEnd {
    pub fn remaining(self, engine: &Engine) -> Option<f32> {
        Some(self.0?.secs_since(engine.now()?).max(0.0))
    }
}

/// Without their seconds left
pub fn shown_effects(engine: &Engine) -> Vec<(LiveEffect, EffectEnd)> {
    let Some(now) = engine.now() else {
        return Vec::new();
    };
    let mut effects: Vec<_> = engine
        .effects()
        .filter(|view| view.is_visible(now) && view.display_targets.iter().any(|t| *t != DisplayTarget::None))
        .map(|view| {
            let effect = LiveEffect {
                id: view.id.to_owned(),
                name: view.name.to_owned(),
                source: view.source.into(),
                target: view.target.into(),
                is_mine: view.is_mine,
                stacks: view.stacks,
                ready: view.state == EffectState::Ready,
                display_targets: view
                    .display_targets
                    .iter()
                    .copied()
                    .filter(|target| *target != DisplayTarget::None)
                    .collect(),
                remaining_secs: None,
                total_secs: view.total_secs,
                color: view.color,
                icon_ability_id: Some(view.icon_ability_id).filter(|id| *id != 0),
            };
            (effect, EffectEnd(view.ends_at))
        })
        .collect();
    effects.sort_by(|(a, _), (b, _)| (&a.id, a.target.id, a.source.id).cmp(&(&b.id, b.target.id, b.source.id)));
    effects
}

// ═══════════════════════════════════════════════════════════════════════════
// Cues
// ═══════════════════════════════════════════════════════════════════════════

/// Alerts that count down come again on every tick: only their first is kept
#[derive(Default)]
pub struct NewCues {
    counting: HashSet<(String, usize)>,
}

impl NewCues {
    pub fn of(&mut self, cues: Vec<Cue>) -> Vec<LiveCue> {
        let mut counting = HashSet::new();
        let mut new = Vec::new();
        for cue in cues {
            if let CueKind::Text(alert) = &cue.kind
                && alert.remaining_secs.is_some()
            {
                let alert = (cue.id.clone(), alert.nth);
                let again = self.counting.contains(&alert) || counting.contains(&alert);
                counting.insert(alert);
                if again {
                    continue;
                }
            }
            new.push(live_cue(cue));
        }
        self.counting = counting;
        new
    }
}

fn live_cue(cue: Cue) -> LiveCue {
    LiveCue {
        source: match cue.source {
            baras_engine::CueSource::Timer => CueSource::Timer,
            baras_engine::CueSource::Effect => CueSource::Effect,
        },
        id: cue.id,
        action: match cue.kind {
            CueKind::Countdown { seconds, .. } => CueAction::Countdown { seconds },
            CueKind::Sound { file } => CueAction::Sound { file },
            CueKind::Text(alert) => CueAction::ShowText { color: alert.color },
        },
        text: cue.speech,
    }
}
