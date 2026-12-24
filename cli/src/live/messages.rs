use baras_core::Engine;
use baras_core::context::resolve;
use baras_core::effects::DisplayTarget;
use baras_core::effects::tracker::{EffectState, ViewEntity};
use baras_core::engine::{self, Cue, CueKind, FightView, GameTime};
use baras_core::output::{
    BarState, CueAction, CueSource, EntityRef, LiveBoss, LiveCue, LiveEffect, LiveFight, LiveTimer, PlayerReport,
};
use baras_core::timers::{self, TimerBar, TimerDisplayTarget};

// ═══════════════════════════════════════════════════════════════════════════
// Fight
// ═══════════════════════════════════════════════════════════════════════════

pub fn live_fight(engine: &Engine, fight: &FightView) -> LiveFight {
    let boss = fight.boss();
    let phase = fight.phase();
    let npcs = &engine.cache().current_encounter().roster.npcs;
    let mut bosses = fight.boss_health();
    bosses.sort_by_key(|boss| (boss.first_seen_at, boss.entity_id));
    let mut players: Vec<_> = fight.players().iter().map(PlayerReport::from).collect();
    players.sort_unstable_by_key(|player| player.id);
    LiveFight {
        encounter_id: fight.encounter_id(),
        elapsed_secs: fight.elapsed_secs(),
        boss_id: boss.map(|boss| boss.id.clone()),
        boss_name: boss.map(|boss| boss.name.clone()),
        phase: phase.map(str::to_owned),
        phase_name: boss
            .and_then(|boss| boss.phases.iter().find(|p| Some(p.id.as_str()) == phase))
            .map(|phase| phase.name.clone()),
        bosses: bosses
            .into_iter()
            .map(|boss| LiveBoss {
                entity_id: boss.entity_id,
                npc_id: npcs.get(&boss.entity_id).map_or(0, |npc| npc.class_id),
                name: boss.name,
                hp: boss.current,
                max_hp: boss.max,
            })
            .collect(),
        players,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Timers
// ═══════════════════════════════════════════════════════════════════════════

/// Soonest first. Timers that only sound are left out: their cues are sent
pub fn shown_timers(engine: &Engine) -> Vec<TimerBar> {
    let Some(now) = engine.now() else {
        return Vec::new();
    };
    let mut bars = engine.boss_timers();
    bars.retain(|bar| bar.is_visible(now) && bar.display_targets.iter().any(|t| *t != TimerDisplayTarget::None));
    bars.sort_by(|a, b| (a.ends_at, &a.id, a.instance).cmp(&(b.ends_at, &b.id, b.instance)));
    bars
}

pub fn live_timer(engine: &Engine, bar: &TimerBar) -> LiveTimer {
    LiveTimer {
        id: bar.id.clone(),
        name: bar.name.clone(),
        target: bar.instance.map(|id| EntityRef {
            id,
            name: name_of(engine, id),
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

fn name_of(engine: &Engine, id: i64) -> String {
    let roster = &engine.cache().current_encounter().roster;
    let npc = roster.npcs.get(&id).map(|npc| npc.name);
    npc.or_else(|| roster.players.get(&id).map(|player| player.name))
        .map(|name| resolve(name).to_string())
        .unwrap_or_default()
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
                source: entity(view.source),
                target: entity(view.target),
                is_mine: view.is_mine,
                stacks: view.stacks,
                ready: view.state == EffectState::Ready,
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

fn entity(entity: ViewEntity) -> EntityRef {
    EntityRef {
        id: entity.id,
        name: entity.name().to_owned(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Cues
// ═══════════════════════════════════════════════════════════════════════════

pub fn live_cue(cue: Cue) -> LiveCue {
    LiveCue {
        source: match cue.source {
            engine::CueSource::Timer => CueSource::Timer,
            engine::CueSource::Effect => CueSource::Effect,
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
