use std::collections::HashSet;

use baras_types::EffectHolder;

use super::{Start, StartedBy};
use crate::dsl::Trigger;
use crate::effects::{DefId, EffectTracker};
use crate::fight::{Fight, FightState};
use crate::name::Name;

/// The effect, which of its triggers, and who is below that one's line
pub(in crate::effects) type LowHealth = HashSet<(DefId, usize, i64)>;

impl EffectTracker {
    /// Those that start when someone falls below a line. Without a length they last until that is over
    pub(in crate::effects) fn start_on_health(&mut self, encounter: &Fight) {
        let Some(at) = self.players.game_effects.health.heard_at.take() else {
            return;
        };
        if self.definitions.started_by_health().is_empty() {
            return;
        }
        self.players.game_effects.now = at;
        let health = &self.players.game_effects.health;
        let Some(player) = self.players.local_id.and_then(|id| health.who(id)) else {
            return;
        };
        let ctx = self.players.filter_ctx(encounter);
        let is_fighting = encounter.lifecycle.state == FightState::InCombat;

        let mut due = Vec::new();
        for &def_id in self.definitions.started_by_health() {
            let def = self.definitions.def(def_id);
            if !def.enabled || !(is_fighting || def.track_outside_combat) {
                continue;
            }
            let mut low = Vec::new();
            for (nth, branch) in def.trigger.branches().into_iter().enumerate() {
                let Trigger::HealthBelow { on, percent } = branch else {
                    continue;
                };
                let id = match on {
                    EffectHolder::Player => Some(player.id),
                    EffectHolder::Target => self.players.local_target_id(),
                    EffectHolder::HitTarget => None,
                };
                let Some((who, now_at)) = id.and_then(|id| Some((health.who(id)?, health.percent(id, at)?))) else {
                    continue;
                };
                if now_at >= *percent {
                    self.low_health.remove(&(def_id, nth, who.id));
                    continue;
                }
                low.push(who.id);
                let is_new = self.low_health.insert((def_id, nth, who.id));
                let is_this = |trigger: &Trigger| std::ptr::eq(trigger, branch);
                if is_new && self.players.is_started_by(&ctx, def, player, who, is_this) {
                    due.push((def_id, who));
                }
            }
            if def.duration_secs.is_none() {
                self.low_health.retain(|(of, _, id)| *of != def_id || low.contains(id));
                for (key, effect) in &mut self.active_effects {
                    if key.def == def_id && !low.contains(&effect.target_entity_id) {
                        effect.mark_removed();
                    }
                }
            }
        }

        for (def_id, who) in due {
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
                    charges: None,
                },
            );
        }
    }
}
