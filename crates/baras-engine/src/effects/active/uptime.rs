use baras_types::Build;

use crate::effects::{ActiveEffect, DisplayTarget, EffectDefinition, EffectTracker};
use crate::game_data::on_side;

impl EffectTracker {
    /// Cheap check before full iteration
    pub fn has_active_effects(&self) -> bool {
        !self.active_effects.is_empty()
    }

    /// Hidden ones too, in no particular order
    pub fn active_effects(&self) -> impl Iterator<Item = (&EffectDefinition, &ActiveEffect)> {
        (self.active_effects.iter()).map(|(key, effect)| (&self.definitions.def(key.def).def, effect))
    }

    #[cfg(test)]
    pub(crate) fn active_effects_mut(&mut self) -> impl Iterator<Item = &mut ActiveEffect> {
        self.active_effects.values_mut()
    }

    /// Fail-closed: empty until the local discipline is known, so placeholders never show for the wrong class.
    pub fn uptime_definitions(&self, target: DisplayTarget) -> Vec<&EffectDefinition> {
        let Some(discipline) = self.players.local_discipline.as_ref() else {
            return Vec::new();
        };
        // A buff that comes and goes must not make the placeholder blink
        let build = Build {
            running: None,
            ..self.players.local_build()
        };
        let mut defs: Vec<_> = self
            .definitions
            .enabled()
            .filter(|def| {
                def.track_uptime
                    && def.displays_on(target)
                    && def.content.includes(self.players.is_pvp)
                    && (def.disciplines.is_empty() || def.disciplines.contains(discipline))
                    && build.may_meet_all(&def.conditions)
                    && build.has_one_of(&def.comes_from)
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
            let def = self.definitions.def(key.def);
            if effect.is_removed() || !def.track_uptime {
                continue;
            }
            let last = effect.icon_ability_id(def);
            match self.uptime_last_icons.get_mut(&def.id) {
                Some(icon) => *icon = last,
                None => {
                    self.uptime_last_icons.insert(def.id.clone(), last);
                }
            }
        }
    }

    /// On player logout (new blank log or game exit): clears the discipline so placeholders stop, and re-arms
    /// `track_uptime_after_first`.
    pub fn clear_uptime_tracking(&mut self) {
        self.players.local_discipline = None;
        self.uptime_last_icons.clear();
    }

    /// Last-activated icon this session, else the definition's static fallback.
    pub fn uptime_placeholder_icon(&self, def: &EffectDefinition) -> u64 {
        self.uptime_last_icons
            .get(&def.id)
            .copied()
            .unwrap_or_else(|| on_side(def.uptime_icon_id(), self.is_local_republic()))
    }

    pub fn is_local_republic(&self) -> bool {
        self.players.local_discipline.is_some_and(|d| d.is_republic())
    }
}
