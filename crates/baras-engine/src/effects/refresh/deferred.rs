use super::{AoeRefreshCollecting, PendingAoeRefresh};
use crate::effects::{EffectKey, EffectTracker};
use crate::game_time::GameTime;
use crate::name::Name;

impl EffectTracker {
    pub(in crate::effects) fn setup_pending_aoe_refresh(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        source_id: i64,
        timestamp: GameTime,
        primary_target: i64,
    ) {
        if self
            .definitions
            .is_aoe_refresh(ability_id as u64, ability_name.as_str())
        {
            self.pending.aoe = Some(PendingAoeRefresh {
                ability_id,
                source_id,
                timestamp,
                primary_target,
            });
            self.pending.collecting = None;
        }
    }

    /// Strict (default): only damage within ±10ms of the primary target hit refreshes, so dot ticks can't
    /// false-refresh. Immediate (`aoe_refresh_immediate`): any damage from the ability after activation.
    pub(in crate::effects) fn handle_damage_for_aoe_refresh(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        target_id: i64,
        timestamp: GameTime,
    ) {
        // Longer than any grenade travel time
        const PENDING_TIMEOUT_MS: i64 = 2000;
        const COLLECT_WINDOW_MS: i64 = 10;

        if let Some(ref mut collecting) = self.pending.collecting
            && collecting.ability_id == ability_id
        {
            let diff_ms = (timestamp - collecting.anchor_timestamp).num_milliseconds().abs();
            if diff_ms <= COLLECT_WINDOW_MS {
                if !collecting.targets.contains(&target_id) {
                    collecting.targets.push(target_id);
                }
                return;
            } else {
                self.finalize_aoe_refresh();
            }
        }

        let Some(ref pending) = self.pending.aoe else {
            return;
        };

        if pending.ability_id != ability_id {
            return;
        }

        let elapsed_ms = (timestamp - pending.timestamp).num_milliseconds();
        if elapsed_ms > PENDING_TIMEOUT_MS {
            self.pending.aoe = None;
            return;
        }

        let source_id = pending.source_id;
        let primary_target = pending.primary_target;

        self.refresh_aoe_immediate(ability_id, ability_name, source_id, target_id, timestamp);

        if target_id == primary_target {
            self.pending.collecting = Some(AoeRefreshCollecting {
                ability_id,
                ability_name,
                source_id,
                anchor_timestamp: timestamp,
                targets: vec![target_id],
            });
            self.pending.aoe = None;
        }
    }

    pub(in crate::effects) fn refresh_aoe_immediate(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        source_id: i64,
        target_id: i64,
        timestamp: GameTime,
    ) {
        let refreshable: Vec<_> = self
            .definitions
            .find_refreshable_by(ability_id as u64, Some(ability_name.as_str()))
            .into_iter()
            .filter(|(_, def)| def.aoe_refresh_immediate)
            .map(|(id, def)| (id, def.refresh_scope, self.timing.duration(def, timestamp)))
            .collect();

        for (def_id, scope, duration) in &refreshable {
            let key = EffectKey::for_scope(*def_id, *scope, source_id, target_id);
            if let Some(effect) = self.active_effects.get_mut(&key)
                && !effect.is_removed()
            {
                effect.refresh(timestamp, *duration);
            }
        }
    }

    pub(in crate::effects) fn finalize_aoe_refresh(&mut self) {
        let Some(collecting) = self.pending.collecting.take() else {
            return;
        };

        let refreshable_def_ids: Vec<_> = self
            .definitions
            .find_refreshable_by(collecting.ability_id as u64, Some(collecting.ability_name.as_str()))
            .into_iter()
            .filter(|(_, def)| !def.aoe_refresh_immediate)
            .map(|(id, def)| {
                (
                    id,
                    def.refresh_scope,
                    self.timing.duration(def, collecting.anchor_timestamp),
                )
            })
            .collect();

        for target_id in collecting.targets {
            for (def_id, scope, duration) in &refreshable_def_ids {
                let key = EffectKey::for_scope(*def_id, *scope, collecting.source_id, target_id);
                if let Some(effect) = self.active_effects.get_mut(&key)
                    && !effect.is_removed()
                {
                    effect.refresh(collecting.anchor_timestamp, *duration);
                }
            }
        }
    }

    pub(in crate::effects) fn handle_damage_for_dot_refresh(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        target_id: i64,
        timestamp: GameTime,
    ) {
        const PENDING_TIMEOUT_MS: i64 = 2000;

        let Some(ref pending) = self.pending.dot else {
            return;
        };

        if pending.ability_id != ability_id {
            return;
        }

        // Lifesteal heals on the caster share the DOT's ability ID; leave pending for the enemy hit.
        if Some(target_id) == self.players.local_id {
            return;
        }

        let elapsed_ms = (timestamp - pending.timestamp).num_milliseconds();
        if elapsed_ms > PENDING_TIMEOUT_MS {
            self.pending.dot = None;
            return;
        }

        // With a target snapshot, other targets ticking the same DOT are bystanders.
        if pending.target_id.is_some_and(|t| t != target_id) {
            return;
        }

        let source_id = pending.source_id;
        self.pending.dot = None;

        // `on_first_damage` defaults to DotTracker effects, but any display target can opt in.
        let name = Some(ability_name.as_str());
        let refreshable_def_ids: Vec<_> = self
            .definitions
            .find_refreshable_by(ability_id as u64, name)
            .into_iter()
            .filter(|(_, def)| {
                def.find_refresh_ability(ability_id as u64, name)
                    .is_some_and(|ra| ra.refresh_on_first_damage(def.tracking.refreshes_on_hit))
            })
            .map(|(id, def)| (id, def.refresh_scope, self.timing.duration(def, timestamp)))
            .collect();

        for (def_id, scope, duration) in &refreshable_def_ids {
            let key = EffectKey::for_scope(*def_id, *scope, source_id, target_id);
            if let Some(effect) = self.active_effects.get_mut(&key)
                && !effect.is_removed()
            {
                effect.refresh(timestamp, *duration);
            }
        }
    }
}
