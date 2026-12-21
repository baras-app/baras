use super::*;

impl EffectTracker {
    /// Cheap check before full iteration
    pub fn has_active_effects(&self) -> bool {
        !self.active_effects.is_empty()
    }

    pub fn active_effects(&self) -> impl Iterator<Item = &ActiveEffect> {
        self.active_effects.values()
    }

    pub fn active_effects_mut(&mut self) -> impl Iterator<Item = &mut ActiveEffect> {
        self.active_effects.values_mut()
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Categorized Output Methods (by DisplayTarget)
    // ─────────────────────────────────────────────────────────────────────────────

    pub fn effects_on(&self, target: DisplayTarget) -> impl Iterator<Item = &ActiveEffect> {
        self.active_effects
            .values()
            .filter(move |e| e.is_displayed() && e.display_targets.contains(&target))
    }

    /// Fail-closed: empty until the local discipline is known, so placeholders never show for the wrong class.
    pub fn uptime_definitions(&self, target: DisplayTarget) -> Vec<&EffectDefinition> {
        let Some(discipline) = self.local_player_discipline.as_ref() else {
            return Vec::new();
        };
        let mut defs: Vec<_> = self
            .definitions
            .enabled()
            .filter(|def| {
                def.track_uptime
                    && def.displays_on(target)
                    && (def.disciplines.is_empty() || def.disciplines.contains(discipline))
                    && (!def.track_uptime_after_first || self.uptime_last_icons.contains_key(&def.id))
            })
            .collect();
        // Stable pin order regardless of HashMap iteration
        defs.sort_by(|a, b| a.id.cmp(&b.id));
        defs
    }

    /// Retained after the effect ends, so multi-effect definitions keep their placeholder on the last-used variant.
    pub fn remember_uptime_icons(&mut self) {
        for (key, effect) in &self.active_effects {
            if effect.is_removed() || !self.definitions.def(key.def).track_uptime {
                continue;
            }
            match self.uptime_last_icons.get_mut(&effect.definition_id) {
                Some(icon) => *icon = effect.icon_ability_id,
                None => {
                    self.uptime_last_icons
                        .insert(effect.definition_id.clone(), effect.icon_ability_id);
                }
            }
        }
    }

    /// On player logout (new blank log or game exit): clears the discipline so placeholders stop, and re-arms
    /// `track_uptime_after_first`.
    pub fn clear_uptime_tracking(&mut self) {
        self.local_player_discipline = None;
        self.uptime_last_icons.clear();
    }

    pub fn definition(&self, id: &str) -> Option<&EffectDefinition> {
        self.definitions.get(id)
    }

    /// Last-activated icon this session, else the definition's static fallback.
    pub fn uptime_placeholder_icon(&self, def: &EffectDefinition) -> u64 {
        self.uptime_last_icons
            .get(&def.id)
            .copied()
            .unwrap_or_else(|| def.uptime_icon_id())
    }

    pub fn dot_tracker_effects(&self) -> std::collections::HashMap<i64, Vec<&ActiveEffect>> {
        let mut by_target: std::collections::HashMap<i64, Vec<&ActiveEffect>> = std::collections::HashMap::new();
        for effect in self.active_effects.values() {
            if effect.is_displayed() && effect.display_targets.contains(&DisplayTarget::DotTracker) {
                by_target.entry(effect.target_entity_id).or_default().push(effect);
            }
        }
        by_target
    }

    /// By id, not name, so two NPCs sharing a name don't share icons.
    pub fn boss_health_effects_by_target_id(&self) -> std::collections::HashMap<i64, Vec<&ActiveEffect>> {
        let mut by_target: std::collections::HashMap<i64, Vec<&ActiveEffect>> = std::collections::HashMap::new();
        for effect in self.active_effects.values() {
            if effect.is_displayed() && effect.display_targets.contains(&DisplayTarget::BossHealth) {
                by_target.entry(effect.target_entity_id).or_default().push(effect);
            }
        }
        by_target
    }
}
