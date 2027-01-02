mod active;
mod alerts;
mod definitions;
mod ends;
mod modifiers;
mod players;
mod refresh;
mod signal;
mod starts;
mod timing;

#[cfg(test)]
mod tracker_tests;

use jiff::SignedDuration;
use std::collections::HashMap;

use crate::cue::{CueQueue, CueSource};
use crate::engine::Talents;
use crate::game_data::Discipline;
use crate::game_time::GameTime;
use crate::signal::EntityRef;

use modifiers::{SeenStacks, StacksKey};
use players::Players;
use refresh::PendingRefreshes;
use starts::HeldStates;
use timing::Timing;

pub use active::{ActiveEffect, EffectKey, EffectState, EffectView, EndCause, Lifecycle};
pub use definitions::{
    AbilitySelector, AlertMoment, DefinitionConfig, DefinitionSet, DisplayTarget, EFFECTS_DSL_VERSION,
    EffectDefinition, EffectSelector, EntityFilter, RefreshAbility, RefreshTrigger, TrackedPer, UserEffects,
    UserEffectsError, eq_ignoring_toggles, parse_effect_definitions, upgraded_import,
};
pub(crate) use definitions::{CastHolder, DefId, LoadedEffect, parse_unchecked, user_overrides};

/// A log untouched for this long when opened is a session that is over
const SESSION_TIMEOUT: SignedDuration = SignedDuration::from_mins(20);

#[derive(Debug)]
pub struct EffectTracker {
    definitions: DefinitionSet,

    active_effects: HashMap<EffectKey, ActiveEffect>,

    /// When a log already on disk was opened; effects that ended by then drop without an end alert
    opened_at: Option<GameTime>,

    /// Opened after its session timed out: no-duration effects last seen by then drop with it
    session_ended_at: Option<GameTime>,

    players: Players,

    timing: Timing,

    pending: PendingRefreshes,

    new_targets: Vec<EntityRef>,

    cues: CueQueue,

    last_seen_stacks: HashMap<StacksKey, SeenStacks>,

    held_states: HeldStates,
    states_asked_at: Option<GameTime>,

    /// Definition id -> icon ability id, kept after the effect ends so multi-effect definitions keep
    /// their placeholder on the variant the player last used.
    uptime_last_icons: HashMap<String, u64>,

    /// Instanced areas log AreaEntered twice (plain, then difficulty-qualified) with the effect restatement
    /// in between, so same-area re-entries skip the wipe.
    last_area_id: Option<i64>,
}

impl Default for EffectTracker {
    fn default() -> Self {
        Self::new(DefinitionSet::new())
    }
}

impl EffectTracker {
    pub fn new(definitions: DefinitionSet) -> Self {
        Self {
            definitions,
            active_effects: HashMap::new(),
            opened_at: None,
            session_ended_at: None,
            players: Players::default(),
            timing: Timing::default(),
            pending: PendingRefreshes::default(),
            new_targets: Vec::new(),
            cues: CueQueue::new(CueSource::Effect),
            last_seen_stacks: HashMap::new(),
            held_states: HeldStates::default(),
            states_asked_at: None,
            uptime_last_icons: HashMap::new(),
            last_area_id: None,
        }
    }

    pub fn set_player_context(&mut self, player_id: i64, discipline_id: i64) {
        self.players.local_id = Some(player_id);
        self.players.local_discipline = Discipline::from_guid(discipline_id);
    }

    /// For a log read from the middle on: what its lines before that said
    pub(crate) fn resume_in(&mut self, area_id: i64, disciplines: impl Iterator<Item = (i64, i64)>) {
        self.last_area_id = (area_id != 0).then_some(area_id);
        self.players.disciplines = disciplines
            .filter_map(|(player_id, discipline_id)| Some((player_id, Discipline::from_guid(discipline_id)?)))
            .collect();
    }

    pub(crate) fn set_alacrity(&mut self, alacrity_percent: f32) {
        self.timing.alacrity_percent = alacrity_percent;
    }

    pub(crate) fn set_latency(&mut self, latency_ms: i16) {
        self.timing.latency_ms = latency_ms;
    }

    pub(crate) fn set_talents(&mut self, talents: Talents) {
        self.players.talents = talents;
    }

    pub(crate) fn set_opened_at(&mut self, last_line: GameTime, age: SignedDuration) {
        let now = last_line + age;
        self.opened_at = Some(now);
        self.session_ended_at = (age > SESSION_TIMEOUT).then_some(last_line);
    }

    pub fn set_definitions(&mut self, definitions: DefinitionSet) {
        let old = std::mem::take(&mut self.active_effects);
        self.active_effects = old
            .into_iter()
            .filter_map(|(key, mut effect)| {
                let old_def = self.definitions.def(key.def);
                let def_id = definitions.id_of(&old_def.id)?;
                let def = definitions.def(def_id);
                if !def.enabled {
                    return None;
                }
                // An end alert added mid-flight must not fire for an instance
                // that started without one
                let has_end = |def: &EffectDefinition| def.alerts.iter().any(|alert| alert.on.is_end());
                if has_end(def) && !has_end(old_def) {
                    effect.on_end_alert_fired = true;
                }
                effect.set_display_template(def);
                Some((EffectKey { def: def_id, ..key }, effect))
            })
            .collect();

        let old = std::mem::replace(&mut self.definitions, definitions);
        let new_id = |id| self.definitions.id_of(&old.def(id).id);
        self.held_states = (self.held_states.drain())
            .filter_map(|(def, nth, who)| Some((new_id(def)?, nth, who)))
            .collect();
        self.timing.lockouts.renumber(new_id);
    }

    pub fn take_new_targets(&mut self) -> Vec<EntityRef> {
        std::mem::take(&mut self.new_targets)
    }
}
