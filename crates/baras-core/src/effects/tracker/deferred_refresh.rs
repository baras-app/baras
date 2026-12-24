use super::*;

impl EffectTracker {
    pub(super) fn setup_pending_aoe_refresh(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        timestamp: NaiveDateTime,
        primary_target: i64,
    ) {
        if self
            .definitions
            .is_aoe_refresh(ability_id as u64, crate::context::resolve(ability_name))
        {
            self.pending_aoe_refresh = Some(PendingAoeRefresh {
                ability_id,
                source_id,
                timestamp,
                primary_target,
            });
            self.aoe_collecting = None;
        }
    }

    /// Strict (default): only damage within ±10ms of the primary target hit refreshes, so dot ticks can't
    /// false-refresh. Immediate (`aoe_refresh_immediate`): any damage from the ability after activation.
    pub(super) fn handle_damage_for_aoe_refresh(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        target_id: i64,
        timestamp: NaiveDateTime,
    ) {
        // Longer than any grenade travel time
        const PENDING_TIMEOUT_MS: i64 = 2000;
        const COLLECT_WINDOW_MS: i64 = 10;

        if let Some(ref mut collecting) = self.aoe_collecting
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

        let Some(ref pending) = self.pending_aoe_refresh else {
            return;
        };

        if pending.ability_id != ability_id {
            return;
        }

        let elapsed_ms = (timestamp - pending.timestamp).num_milliseconds();
        if elapsed_ms > PENDING_TIMEOUT_MS {
            self.pending_aoe_refresh = None;
            return;
        }

        let source_id = pending.source_id;
        let primary_target = pending.primary_target;

        self.refresh_aoe_immediate(ability_id, ability_name, source_id, target_id, timestamp);

        if target_id == primary_target {
            self.aoe_collecting = Some(AoeRefreshCollecting {
                ability_id,
                ability_name,
                source_id,
                anchor_timestamp: timestamp,
                targets: vec![target_id],
            });
            self.pending_aoe_refresh = None;
        }
    }

    pub(super) fn refresh_aoe_immediate(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        source_id: i64,
        target_id: i64,
        timestamp: NaiveDateTime,
    ) {
        let refreshable: Vec<_> = self
            .definitions
            .find_refreshable_by(ability_id as u64, Some(crate::context::resolve(ability_name)))
            .into_iter()
            .filter(|(_, def)| def.aoe_refresh_immediate)
            .map(|(id, def)| (id, def.refresh_scope, self.effective_duration(def, timestamp)))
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

    pub(super) fn finalize_aoe_refresh(&mut self) {
        let Some(collecting) = self.aoe_collecting.take() else {
            return;
        };

        let refreshable_def_ids: Vec<_> = self
            .definitions
            .find_refreshable_by(
                collecting.ability_id as u64,
                Some(crate::context::resolve(collecting.ability_name)),
            )
            .into_iter()
            .filter(|(_, def)| !def.aoe_refresh_immediate)
            .map(|(id, def)| {
                (
                    id,
                    def.refresh_scope,
                    self.effective_duration(def, collecting.anchor_timestamp),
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

    pub(super) fn handle_damage_for_dot_refresh(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        target_id: i64,
        timestamp: NaiveDateTime,
    ) {
        const PENDING_TIMEOUT_MS: i64 = 2000;

        let Some(ref pending) = self.pending_dot_refresh else {
            return;
        };

        if pending.ability_id != ability_id {
            return;
        }

        // Lifesteal heals on the caster share the DOT's ability ID; leave pending for the enemy hit.
        if Some(target_id) == self.local_player_id {
            return;
        }

        let elapsed_ms = (timestamp - pending.timestamp).num_milliseconds();
        if elapsed_ms > PENDING_TIMEOUT_MS {
            self.pending_dot_refresh = None;
            return;
        }

        // With a target snapshot, other targets ticking the same DOT are bystanders.
        if pending.target_id.is_some_and(|t| t != target_id) {
            return;
        }

        let source_id = pending.source_id;
        self.pending_dot_refresh = None;

        // `on_first_damage` defaults to DotTracker effects, but any display target can opt in.
        let name = Some(crate::context::resolve(ability_name));
        let refreshable_def_ids: Vec<_> = self
            .definitions
            .find_refreshable_by(ability_id as u64, name)
            .into_iter()
            .filter(|(_, def)| {
                let is_dot_tracker = def.display_targets.contains(&DisplayTarget::DotTracker);
                def.find_refresh_ability(ability_id as u64, name)
                    .is_some_and(|ra| ra.refresh_on_first_damage(is_dot_tracker))
            })
            .map(|(id, def)| (id, def.refresh_scope, self.effective_duration(def, timestamp)))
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

    /// Takes the field so it can run while `self.definitions` is borrowed.
    pub(super) fn clear_pending_dot_refresh(pending: &mut Option<PendingDotRefresh>, action_id: i64, target_id: i64) {
        if pending
            .as_ref()
            .is_some_and(|p| p.ability_id == action_id && p.target_id.is_none_or(|t| t == target_id))
        {
            *pending = None;
        }
    }
}
