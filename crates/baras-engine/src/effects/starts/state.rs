use std::collections::HashSet;

use baras_types::{Condition, EffectHolder};

use super::{Start, StartedBy};
use crate::dsl::Trigger;
use crate::effects::{DefId, EffectTracker, EndCause};
use crate::fight::{Fight, FightState};
use crate::game_time::GameTime;
use crate::name::Name;

/// The effect, which of its triggers, and whom that one is true for
pub(in crate::effects) type HeldStates = HashSet<(DefId, usize, i64)>;

impl EffectTracker {
    /// Starts those whose state became true with the last line. Without a length they last until it is over
    pub(in crate::effects) fn follow_states(&mut self, encounter: &Fight) {
        if let Some(at) = self.players.game_effects.health.heard_at.take() {
            self.ask_states(encounter, at);
        }
    }

    /// Between lines: what ended with the last one still counted at its very moment, and `ability_used` runs out
    pub(crate) fn follow_time(&mut self, encounter: &Fight, now: GameTime) {
        if self.states_asked_at.is_some_and(|asked| asked < now) {
            self.ask_states(encounter, now);
        }
    }

    fn ask_states(&mut self, encounter: &Fight, at: GameTime) {
        if self.definitions.started_by_state().is_empty() {
            return;
        }
        // Lines come after ticks that were ahead of them
        let asked_at = self.states_asked_at.max(Some(at));
        self.states_asked_at = asked_at;
        self.players.game_effects.now = asked_at.unwrap_or(at);
        let health = &self.players.game_effects.health;
        // Nobody once dead
        let player = self.players.local_id.and_then(|id| health.who(id));
        let target = self.players.local_target_id().and_then(|id| health.who(id));
        let ctx = self.players.filter_ctx(encounter);
        let is_fighting = encounter.lifecycle.state == FightState::InCombat;

        let mut due = Vec::new();
        for &def_id in self.definitions.started_by_state() {
            let def = self.definitions.def(def_id);
            let is_asked =
                def.enabled && def.content.includes(self.players.is_pvp) && (is_fighting || def.track_outside_combat);
            let (mut on, mut off) = (Vec::new(), Vec::new());
            if is_asked && let Some(player) = player {
                for (nth, branch) in def.trigger.branches().into_iter().enumerate() {
                    let who = match branch {
                        Trigger::HealthBelow { on, .. } => match on {
                            EffectHolder::Player => Some(player),
                            EffectHolder::Target => target,
                            EffectHolder::HitTarget => None,
                        },
                        // Without a target the player's own conditions can still be enough
                        Trigger::While if def.conditions.iter().any(Condition::asks_target) => target.or(Some(player)),
                        Trigger::While => Some(player),
                        _ => continue,
                    };
                    let Some(who) = who else {
                        continue;
                    };
                    let is_true = match branch {
                        Trigger::HealthBelow { percent, .. } => health.percent(who.id, at).map(|now| now < *percent),
                        _ => {
                            let mut build = self.players.local_build();
                            if let Some(running) = &mut build.running {
                                running.target_id = target.map(|target| target.id);
                            }
                            build.answer_all(&def.conditions)
                        }
                    };
                    let state = (def_id, nth, who.id);
                    match is_true {
                        Some(true) => on.push(who.id),
                        Some(false) => {
                            if self.held_states.remove(&state) {
                                off.push(who.id);
                            }
                            continue;
                        }
                        None => continue,
                    }
                    let is_this = |trigger: &Trigger| std::ptr::eq(trigger, branch);
                    // Held once it started: what else it asks for may come later
                    if !self.held_states.contains(&state) && self.players.is_started_by(&ctx, def, player, who, is_this)
                    {
                        self.held_states.insert(state);
                        due.push((def_id, player, who));
                    }
                }
            }
            if is_asked && def.duration_secs.is_some() {
                continue;
            }
            self.held_states.retain(|(of, _, id)| {
                let stays = *of != def_id || on.contains(id);
                if !stays {
                    off.push(*id);
                }
                stays
            });
            if def.duration_secs.is_none() {
                for (key, effect) in &mut self.active_effects {
                    let who = effect.target_entity_id;
                    if key.def == def_id && off.contains(&who) && !on.contains(&who) {
                        effect.end(EndCause::StateOver);
                    }
                }
            }
        }

        self.players.game_effects.now = at;
        for (def_id, player, who) in due {
            self.start(
                def_id,
                Start {
                    by: StartedBy::Hit,
                    game_id: 0,
                    source: player.into(),
                    holder: who.into(),
                    cast_target_id: None,
                    ability: Name::default(),
                    effect: Name::default(),
                    at,
                    stacks: None,
                },
            );
        }
    }
}
